// The few classes of JUCE that the mastering chain and the bass amplifiers use, written for this crate: a buffer, a Fourier
// transform, a Linkwitz-Riley filter, oversampling and a queue. Same names and conventions, so that their files stay as
// their authors wrote them.
#pragma once

#include <algorithm>
#include <atomic>
#include <cmath>
#include <complex>
#include <cstdint>
#include <cstring>
#include <memory>
#include <vector>

namespace juce
{
template <typename T> struct MathConstants
{
    static constexpr T pi = static_cast<T> (3.141592653589793238L);
    static constexpr T twoPi = static_cast<T> (2 * 3.141592653589793238L);
};

template <typename T> constexpr T jlimit (T low, T high, T v) noexcept { return v < low ? low : (high < v ? high : v); }
template <typename T> constexpr T jmax (T a, T b) noexcept { return a < b ? b : a; }
template <typename T> constexpr T jmax (T a, T b, T c) noexcept { return jmax (jmax (a, b), c); }
template <typename T> constexpr T jmin (T a, T b) noexcept { return b < a ? b : a; }
template <typename F> int roundToInt (F v) noexcept { return (int) std::lround (v); }
inline int nextPowerOfTwo (int n) noexcept { int p = 1; while (p < n) p <<= 1; return p; }

/// A buffer of its own samples.
template <typename T> class AudioBuffer
{
public:
    AudioBuffer() = default;
    AudioBuffer (int channels, int samples) { setSize (channels, samples); }
    void setSize (int channels, int samples, bool = false, bool = false, bool = false)
    {
        data.assign ((size_t) channels, std::vector<T> ((size_t) samples, T()));
        pointers.clear();
        for (auto& c : data) pointers.push_back (c.data());
        size = samples;
    }
    /// Reads and writes someone else's samples from here on.
    void refer (T* const* from, int channels, int samples) noexcept
    {
        for (int c = 0; c < channels && c < (int) pointers.size(); ++c) pointers[(size_t) c] = from[c];
        size = samples;
    }
    int getNumSamples() const noexcept { return size; }
    int getNumChannels() const noexcept { return (int) pointers.size(); }
    T* getWritePointer (int c, int at = 0) noexcept { return pointers[(size_t) c] + at; }
    const T* getReadPointer (int c, int at = 0) const noexcept { return pointers[(size_t) c] + at; }
    T* const* getArrayOfWritePointers() noexcept { return pointers.data(); }
    void clear() noexcept { for (auto* p : pointers) std::fill (p, p + size, T()); }
    void copyFrom (int c, int at, const AudioBuffer& from, int fc, int fat, int n) noexcept { std::memmove (pointers[(size_t) c] + at, from.pointers[(size_t) fc] + fat, sizeof (T) * (size_t) n); }

private:
    std::vector<std::vector<T>> data;
    std::vector<T*> pointers;
    int size = 0;
};

/// The places of a queue with one writer and one reader.
class AbstractFifo
{
public:
    explicit AbstractFifo (int n) : size (n) {}
    int getNumReady() const noexcept { const int r = start.load (std::memory_order_acquire), w = end.load (std::memory_order_acquire); return w >= r ? w - r : size - r + w; }
    void prepareToWrite (int n, int& s1, int& n1, int& s2, int& n2) const noexcept
    {
        const int w = end.load (std::memory_order_relaxed);
        split (w, std::min (n, size - 1 - getNumReady()), s1, n1, s2, n2);
    }
    void finishedWrite (int n) noexcept { end.store ((end.load (std::memory_order_relaxed) + n) % size, std::memory_order_release); }
    void prepareToRead (int n, int& s1, int& n1, int& s2, int& n2) const noexcept { split (start.load (std::memory_order_relaxed), std::min (n, getNumReady()), s1, n1, s2, n2); }
    void finishedRead (int n) noexcept { start.store ((start.load (std::memory_order_relaxed) + n) % size, std::memory_order_release); }

private:
    void split (int at, int n, int& s1, int& n1, int& s2, int& n2) const noexcept { n = std::max (0, n); s1 = at; n1 = std::min (n, size - at); s2 = 0; n2 = n - n1; }
    int size;
    std::atomic<int> start { 0 }, end { 0 };
};

namespace dsp
{
template <typename T> using Complex = std::complex<T>;
struct ProcessSpec { double sampleRate; uint32_t maximumBlockSize; uint32_t numChannels; };

/// A Fourier transform of 2^order points. The inverse divides by their number.
class FFT
{
public:
    explicit FFT (int order) : n (1 << order), turn ((size_t) n / 2 + 1), work ((size_t) n), swap ((size_t) n)
    {
        for (size_t i = 0; i < turn.size(); ++i) turn[i] = std::complex<float> (std::polar (1.0, -MathConstants<double>::twoPi * (double) i / n));
        for (int i = 0; i < n; ++i) { int r = 0; for (int b = 0; b < order; ++b) r |= ((i >> b) & 1) << (order - 1 - b); swap[(size_t) i] = r; }
    }
    int getSize() const noexcept { return n; }
    void perform (const Complex<float>* in, Complex<float>* out, bool inverse) const noexcept
    {
        const auto* from = in;
        if (in == out) { std::copy (in, in + n, work.begin()); from = work.data(); }
        for (int i = 0; i < n; ++i) out[swap[(size_t) i]] = inverse ? std::conj (from[i]) : from[i];
        for (int len = 2; len <= n; len <<= 1)
            for (int at = 0, half = len / 2, step = n / len; at < n; at += len)
                for (int k = 0; k < half; ++k)
                {
                    const auto a = out[at + k], w = turn[(size_t) (k * step)], b = out[at + k + half];
                    const Complex<float> t (b.real() * w.real() - b.imag() * w.imag(), b.real() * w.imag() + b.imag() * w.real());
                    out[at + k] = a + t;
                    out[at + k + half] = a - t;
                }
        if (inverse) for (int i = 0; i < n; ++i) out[i] = std::conj (out[i]) / (float) n;
    }
    /// `d`: n samples in, n complex values out.
    void performRealOnlyForwardTransform (float* d, bool = false) const noexcept
    {
        auto* c = reinterpret_cast<Complex<float>*> (d);
        for (int i = n; --i >= 0;) c[i] = Complex<float> (d[i], 0.0f);
        perform (c, c, false);
    }
    /// `d`: the first n / 2 + 1 of n complex values in, n samples out.
    void performRealOnlyInverseTransform (float* d) const noexcept
    {
        auto* c = reinterpret_cast<Complex<float>*> (d);
        for (int i = n / 2 + 1; i < n; ++i) c[i] = std::conj (c[n - i]);
        perform (c, c, true);
        for (int i = 0; i < n; ++i) d[i] = c[i].real();
        std::fill (d + n, d + 2 * n, 0.0f);
    }

private:
    int n;
    std::vector<Complex<float>> turn;
    mutable std::vector<Complex<float>> work;
    std::vector<int> swap;
};

enum class LinkwitzRileyFilterType { lowpass, highpass, allpass };

/// Two second-order state-variable stages in a row.
template <typename T> class LinkwitzRileyFilter
{
public:
    void prepare (const ProcessSpec& spec) { fs = spec.sampleRate; state.assign (spec.numChannels, {}); update(); }
    void reset() noexcept { for (auto& s : state) s = {}; }
    void setType (LinkwitzRileyFilterType t) noexcept { type = t; }
    void setCutoffFrequency (T hz) noexcept { cutoff = hz; update(); }
    void processSample (int ch, T x, T& low, T& high) noexcept
    {
        auto& s = state[(size_t) ch];
        T l, b, h;
        stage (x, s.a, s.b, l, b, h);
        const T all = l - R2 * b + h;
        T l2, b2, h2;
        stage (l, s.c, s.d, l2, b2, h2);
        low = l2;
        high = all - l2;
    }
    T processSample (int ch, T x) noexcept
    {
        auto& s = state[(size_t) ch];
        T l, b, h;
        stage (x, s.a, s.b, l, b, h);
        if (type == LinkwitzRileyFilterType::allpass) return l - R2 * b + h;
        T l2, b2, h2;
        stage (type == LinkwitzRileyFilterType::lowpass ? l : h, s.c, s.d, l2, b2, h2);
        return type == LinkwitzRileyFilterType::lowpass ? l2 : h2;
    }

private:
    static constexpr T R2 = static_cast<T> (1.41421356237309504880);
    struct State { T a {}, b {}, c {}, d {}; };
    void stage (T x, T& s1, T& s2, T& l, T& b, T& h) const noexcept
    {
        h = (x - (R2 + g) * s1 - s2) * k;
        b = g * h + s1; s1 = g * h + b;
        l = g * b + s2; s2 = g * b + l;
    }
    void update() noexcept
    {
        g = (T) std::tan (MathConstants<double>::pi * std::min ((double) cutoff, fs * 0.499) / fs);
        k = (T) (1.0 / (1.0 + R2 * g + g * g));
    }
    double fs = 44100.0;
    T cutoff = (T) 2000.0, g {}, k {};
    LinkwitzRileyFilterType type = LinkwitzRileyFilterType::lowpass;
    std::vector<State> state;
};

template <typename T> class AudioBlock
{
public:
    AudioBlock (T* const* from, size_t channels, size_t start, size_t samples) noexcept : count (std::min<size_t> (channels, 2)), n (samples) { for (size_t c = 0; c < count; ++c) p[c] = from[c] + start; }
    AudioBlock (T* const* from, size_t channels, size_t samples) noexcept : AudioBlock (from, channels, 0, samples) {}
    T* getChannelPointer (size_t c) const noexcept { return p[c]; }
    size_t getNumSamples() const noexcept { return n; }
    size_t getNumChannels() const noexcept { return count; }

private:
    T* p[2] {};
    size_t count, n;
};

/// Oversampling in steps of two, each with half-band filters of linear phase.
template <typename T> class Oversampling
{
public:
    enum FilterType { filterHalfBandFIREquiripple, filterHalfBandPolyphaseIIR };
    explicit Oversampling (size_t numChannels) : channels (numChannels) {}

    /// `up` and `down`: how wide the filter's edge is, as a part of the higher rate, and how far down it goes, in dB.
    void addOversamplingStage (FilterType, float upWidth, float upDb, float downWidth, float downDb)
    {
        stages.push_back (std::make_unique<Stage> (channels, HalfBand::taps (upWidth, upDb), HalfBand::taps (downWidth, downDb)));
    }
    void initProcessing (size_t maxBlock) { for (size_t s = 0, n = maxBlock; s < stages.size(); ++s) { n *= 2; stages[s]->prepare (n); } }
    void reset() noexcept { for (auto& s : stages) s->reset(); }
    T getLatencyInSamples() const noexcept
    {
        double sum = 0, rate = 1;
        for (auto& s : stages) { rate *= 2; sum += s->delay() / rate; }
        return (T) sum;
    }
    AudioBlock<T> processSamplesUp (const AudioBlock<T>& in) noexcept
    {
        size_t n = in.getNumSamples();
        T* from[2] { in.getChannelPointer (0), in.getNumChannels() > 1 ? in.getChannelPointer (1) : nullptr };
        for (auto& s : stages)
        {
            for (size_t c = 0; c < channels; ++c) { s->up[c].doubled (from[c], s->out[c].data(), (int) n); from[c] = s->out[c].data(); }
            n *= 2;
        }
        return AudioBlock<T> (from, channels, n);
    }
    void processSamplesDown (AudioBlock<T>& out) noexcept
    {
        size_t n = out.getNumSamples() << stages.size();
        for (size_t i = stages.size(); i-- > 0;)
        {
            n /= 2;
            for (size_t c = 0; c < channels; ++c) stages[i]->down[c].halved (stages[i]->out[c].data(), i > 0 ? stages[i - 1]->out[c].data() : out.getChannelPointer (c), (int) n);
        }
    }

private:
    struct HalfBand
    {
        /// The odd coefficients at one side of the middle, whose own is a half; every other one is 0.
        std::vector<T> side;
        std::vector<T> line;
        int pos = 0;

        static std::vector<T> taps (double width, double db)
        {
            // By Kaiser: as long as the edge and the depth ask for.
            const double depth = std::max (30.0, -db);
            const double beta = depth > 50 ? 0.1102 * (depth - 8.7) : 0.5842 * std::pow (depth - 21, 0.4) + 0.07886 * (depth - 21);
            const int need = (int) std::ceil ((depth - 7.95) / (14.36 * std::max (0.005, width)));
            const int k = std::max (2, (need / 2 + 1) / 2 + 1);   // odd coefficients at each side
            const double half = 2.0 * k;
            auto bessel = [] (double x) { double sum = 1, term = 1; for (int i = 1; i < 60; ++i) { term *= (x / 2 / i) * (x / 2 / i); sum += term; } return sum; };
            std::vector<T> side ((size_t) k);
            double sum = 0;
            std::vector<double> exact ((size_t) k);
            for (int i = 0; i < k; ++i)
            {
                const double at = 2 * i + 1, r = at / half;
                exact[(size_t) i] = std::sin (MathConstants<double>::pi * at / 2) / (MathConstants<double>::pi * at) * bessel (beta * std::sqrt (1 - r * r)) / bessel (beta);
                sum += 2 * exact[(size_t) i];
            }
            for (int i = 0; i < k; ++i) side[(size_t) i] = (T) (exact[(size_t) i] * 0.5 / sum);
            return side;
        }
        explicit HalfBand (std::vector<T> s) : side (std::move (s)), line (side.size() * 8, T()) {}
        void reset() noexcept { std::fill (line.begin(), line.end(), T()); pos = 0; }
        /// Samples at the higher rate that the middle comes after.
        int delay() const noexcept { return 2 * (int) side.size() - 1; }
        T odd (const T* newest) const noexcept
        {
            // `newest[-j]` is the sample j steps back, at the lower rate.
            const int k = (int) side.size();
            T sum {};
            for (int i = 0; i < k; ++i) sum += side[(size_t) i] * (newest[-(k - 1 - i)] + newest[-(k + i)]);
            return sum;
        }
        T* push (T v, int size, int offset) noexcept
        {
            // Written twice, so that a run of them is always in one piece.
            T* l = line.data() + offset;
            l[pos] = v; l[pos + size] = v;
            return l + pos + size;
        }
        void doubled (const T* in, T* out, int n) noexcept
        {
            const int size = 2 * (int) side.size();
            for (int i = 0; i < n; ++i)
            {
                const T* newest = push (in[i], size, 0);
                out[2 * i] = 2 * odd (newest);
                out[2 * i + 1] = newest[-((int) side.size() - 1)];
                pos = pos + 1 == size ? 0 : pos + 1;
            }
        }
        void halved (const T* in, T* out, int n) noexcept
        {
            const int size = 2 * (int) side.size();
            for (int i = 0; i < n; ++i)
            {
                const T* even = push (in[2 * i], size, 0);
                const T* middle = push (in[2 * i + 1], size, 2 * size);
                out[i] = odd (even) + (T) 0.5 * middle[-(int) side.size()];
                pos = pos + 1 == size ? 0 : pos + 1;
            }
        }
    };
    struct Stage
    {
        std::vector<HalfBand> up, down;
        std::vector<std::vector<T>> out;
        Stage (size_t channels, std::vector<T> u, std::vector<T> d) { for (size_t c = 0; c < channels; ++c) { up.emplace_back (u); down.emplace_back (d); } out.resize (channels); }
        void prepare (size_t n) { for (auto& o : out) o.assign (n, T()); reset(); }
        void reset() noexcept { for (auto& f : up) f.reset(); for (auto& f : down) f.reset(); for (auto& o : out) std::fill (o.begin(), o.end(), T()); }
        int delay() const noexcept { return up[0].delay() + down[0].delay(); }
    };
    size_t channels;
    std::vector<std::unique_ptr<Stage>> stages;
};
} // namespace dsp
} // namespace juce
