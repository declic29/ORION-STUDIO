// A sound through an impulse response, without delay: the first samples one by one, the rest in blocks by Fourier.
#pragma once

#include "shim/juce_dsp/juce_dsp.h"

#include <algorithm>
#include <memory>
#include <vector>

/// An impulse response as it is played: its start as it is, the rest as spectra. Made away from the audio thread.
struct Impulse
{
    static constexpr int Head = 64, Small = 64, Middle = 512, Large = 4096;
    using Spectrum = std::vector<std::complex<float>>;
    struct Part { int block = 0; std::vector<Spectrum> parts; };

    std::vector<float> head;   // newest first
    Part small, middle, large;

    explicit Impulse (const std::vector<float>& ir)
    {
        head.assign (Head, 0.0f);
        for (int i = 0; i < Head && i < (int) ir.size(); ++i) head[(size_t) i] = ir[(size_t) i];
        small = part (ir, Small, Head, Middle);
        middle = part (ir, Middle, Middle, Large);
        large = part (ir, Large, Large, (int) ir.size());
    }

private:
    static Part part (const std::vector<float>& ir, int block, int from, int to)
    {
        Part p;
        p.block = block;
        to = std::min (to, (int) ir.size());
        juce::dsp::FFT fft (order (block) + 1);
        std::vector<float> work ((size_t) block * 4, 0.0f);
        for (int at = from; at < to; at += block)
        {
            std::fill (work.begin(), work.end(), 0.0f);
            for (int i = 0; i < block && at + i < to; ++i) work[(size_t) i] = ir[(size_t) (at + i)];
            fft.performRealOnlyForwardTransform (work.data());
            const auto* c = reinterpret_cast<const std::complex<float>*> (work.data());
            p.parts.emplace_back (c, c + block + 1);
        }
        return p;
    }

public:
    static int order (int n) { int o = 0; while ((1 << o) < n) ++o; return o; }
};

/// One channel of it.
class Convolver
{
public:
    /// Takes what an impulse of up to `longest` samples needs.
    void prepare (int longest)
    {
        past.assign (2 * Impulse::Head, 0.0f);
        small.prepare (Impulse::Small, std::min (longest, (int) Impulse::Middle) - Impulse::Head);
        middle.prepare (Impulse::Middle, std::min (longest, (int) Impulse::Large) - Impulse::Middle);
        large.prepare (Impulse::Large, longest - Impulse::Large);
        at = 0;
    }
    void reset() noexcept
    {
        std::fill (past.begin(), past.end(), 0.0f);
        at = 0;
        small.reset(); middle.reset(); large.reset();
    }
    void process (const Impulse& ir, const float* in, float* out, int n) noexcept
    {
        for (int i = 0; i < n; ++i)
        {
            const float x = in[i];
            at = at == 0 ? Impulse::Head - 1 : at - 1;
            past[(size_t) at] = past[(size_t) (at + Impulse::Head)] = x;
            float y = 0.0f;
            const float* p = past.data() + at;
            for (int k = 0; k < Impulse::Head; ++k) y += p[k] * ir.head[(size_t) k];
            out[i] = y + small.next (ir.small, x) + middle.next (ir.middle, x) + large.next (ir.large, x);
        }
    }

private:
    /// The part of the impulse from `block` samples on, or later: blocks of a time, each heard as the next one comes in.
    struct Stage
    {
        int block = 0, at = 0, newest = 0;
        std::unique_ptr<juce::dsp::FFT> fft;
        std::vector<float> in, out, over, work;
        std::vector<Impulse::Spectrum> heard;

        void prepare (int size, int length)
        {
            block = size;
            const int parts = length > 0 ? (length + size - 1) / size : 0;
            heard.assign ((size_t) parts, Impulse::Spectrum ((size_t) size + 1));
            fft = parts > 0 ? std::make_unique<juce::dsp::FFT> (Impulse::order (size) + 1) : nullptr;
            in.assign ((size_t) size, 0.0f); out.assign ((size_t) size, 0.0f); over.assign ((size_t) size, 0.0f);
            work.assign ((size_t) size * 4, 0.0f);
            at = newest = 0;
        }
        void reset() noexcept
        {
            for (auto* b : { &in, &out, &over }) std::fill (b->begin(), b->end(), 0.0f);
            for (auto& h : heard) std::fill (h.begin(), h.end(), std::complex<float>());
            at = newest = 0;
        }
        float next (const Impulse::Part& ir, float x) noexcept
        {
            if (heard.empty()) return 0.0f;
            const float y = out[(size_t) at];
            in[(size_t) at] = x;
            if (++at == block) { at = 0; turn (ir); }
            return y;
        }
        void turn (const Impulse::Part& ir) noexcept
        {
            const size_t bins = (size_t) block + 1, count = heard.size();
            std::copy (in.begin(), in.end(), work.begin());
            std::fill (work.begin() + block, work.end(), 0.0f);
            fft->performRealOnlyForwardTransform (work.data(), true);
            auto* c = reinterpret_cast<std::complex<float>*> (work.data());
            newest = newest == 0 ? (int) count - 1 : newest - 1;
            std::copy (c, c + bins, heard[(size_t) newest].begin());
            std::fill (c, c + bins, std::complex<float>());
            for (size_t p = 0; p < count && p < ir.parts.size(); ++p)
            {
                const auto* a = heard[((size_t) newest + p) % count].data();
                const auto* b = ir.parts[p].data();
                for (size_t k = 0; k < bins; ++k)
                    c[k] += std::complex<float> (a[k].real() * b[k].real() - a[k].imag() * b[k].imag(), a[k].real() * b[k].imag() + a[k].imag() * b[k].real());
            }
            fft->performRealOnlyInverseTransform (work.data());
            for (int i = 0; i < block; ++i)
            {
                out[(size_t) i] = work[(size_t) i] + over[(size_t) i];
                over[(size_t) i] = work[(size_t) (block + i)];
            }
        }
    };
    std::vector<float> past;
    int at = 0;
    Stage small, middle, large;
};
