// Tube Channel: its reduced engine, the one it opens with. The two others solve its circuits, whose files its author keeps.
#include "guests.h"

#include "tube-channel/Plugin/Chain.h"

#include <algorithm>
#include <array>
#include <cmath>
#include <memory>

namespace
{
using tubechannel::channel::ChannelControls;
using tubechannel::channel::Telemetry;

enum P : size_t
{
    instrument, gain, gain20, impedance, phantom, invert, lowcut, plateHigh, preOut,
    comp, threshold, ratio, attack, release, autoDetect, compOut, extSc, ratioLimit,
    eq, low, loShift, high, hiShift, lmLevel, lmFreq, lmX10, lmNarrow, hmLevel, hmFreq, hmX10, hmNarrow,
    master, outLevel,
    inputTrim, outputTrim, alignment, micZ, instZ, stereoLink, mains, mainsVolts, tolerances, seed, noise, psuModel,
    oversampling, autogain, delta, Count
};

double releaseSeconds (double k)
{
    static constexpr double K[] = { 0.0, 0.25, 0.5, 0.75, 1.0 };
    static constexpr double T[] = { 0.097, 0.137, 0.185, 0.267, 1.107 };
    int i = 1;
    while (i < 4 && k > K[i]) ++i;
    return T[i - 1] + (T[i] - T[i - 1]) * (k - K[i - 1]) / (K[i] - K[i - 1]);
}

struct TubeChannel final : Guest
{
    /// One chain for each oversampling: another one is taken up at once.
    std::array<std::unique_ptr<tc::Chain>, 4> chains;
    std::unique_ptr<Telemetry> telemetry[2] { std::make_unique<Telemetry>(), std::make_unique<Telemetry>() };
    std::vector<float> dry[2], other[2];
    double rate = 48000.0, inPower = 0, outPower = 0, match = 1.0;
    int now = 0, channels = 2, block = 512, fade = 0, fadeLength = 480;
    int was = 0;

    TubeChannel() : Guest (Count) {}

    void prepare (double r, int b, int c) override
    {
        rate = r; block = std::max (1, b); channels = std::clamp (c, 1, 2);
        for (int stages = 0; stages < 4; ++stages)
        {
            tc::ChainConfig k;
            k.sampleRate = rate; k.maxBlock = block; k.channels = channels;
            k.quality = tubechannel::dsp::Quality::Eco;
            k.oversamplingStages = stages;
            k.tolerances = on (tolerances); k.seed = choice (seed);
            auto chain = std::make_unique<tc::Chain>();
            chain->prepare (k, {});
            chains[(size_t) stages] = std::move (chain);
        }
        for (auto* set : { dry, other }) for (int ch = 0; ch < 2; ++ch) set[ch].assign ((size_t) block, 0.f);
        now = was = std::clamp (choice (oversampling), 0, 3);
        fade = 0; fadeLength = std::max (1, (int) (0.02 * rate));
        inPower = outPower = 0; match = 1.0;
    }

    void reset() override
    {
        // Its engine has no reset: a chain made again starts at rest.
        try { prepare (rate, block, channels); } catch (...) {}
    }

    ChannelControls controls() const
    {
        ChannelControls c;
        c.instrument = on (instrument); c.gain = v (gain); c.gainPlus20 = on (gain20); c.impedance = v (impedance);
        c.phantom = on (phantom); c.invert = on (invert); c.lowCut = v (lowcut); c.plateHigh = on (plateHigh); c.preOut = v (preOut);
        c.compActive = on (comp); c.threshold = v (threshold); c.ratio = v (ratio); c.attack = v (attack); c.release = v (release);
        c.autoDetect = on (autoDetect); c.compOut = v (compOut); c.externalSidechain = on (extSc); c.limiter = on (ratioLimit);
        c.limiterRelease = releaseSeconds (c.release);
        c.eqActive = on (eq); c.low = v (low); c.high = v (high); c.loShift40 = on (loShift); c.hiShift6k = on (hiShift);
        c.lmLevel = v (lmLevel); c.lmFreq = v (lmFreq); c.lmX10 = on (lmX10); c.lmNarrow = on (lmNarrow);
        c.hmLevel = v (hmLevel); c.hmFreq = v (hmFreq); c.hmX10 = on (hmX10); c.hmNarrow = on (hmNarrow);
        c.master = v (master); c.outPlus4 = on (outLevel); c.micSourceOhms = v (micZ); c.instSourceOhms = v (instZ);
        return c;
    }

    tc::ChainGlobals globals() const
    {
        static constexpr double Align[] = { -14.0, -16.0, -18.0, -20.0, -22.0 };
        tc::ChainGlobals g;
        g.inputTrimDb = v (inputTrim); g.outputTrimDb = v (outputTrim);
        g.alignmentDbfs = Align[std::clamp (choice (alignment), 0, 4)];
        g.stereoLink = on (stereoLink); g.noise = on (noise); g.psuModel = on (psuModel);
        g.mainsHz = on (mains) ? 50.0 : 60.0; g.mainsScale = v (mainsVolts);
        return g;
    }

    void process (float* l, float* r, const float* kl, const float* kr, int frames) override
    {
        for (int at = 0; at < frames; at += block)
        {
            const int n = std::min (block, frames - at);
            part (l + at, r ? r + at : nullptr, kl ? kl + at : nullptr, kr ? kr + at : nullptr, n);
        }
    }

    void part (float* l, float* r, const float* kl, const float* kr, int n)
    {
        if (chains[(size_t) now] == nullptr) return;
        float* io[2] { l, r };
        const int nch = r == nullptr ? 1 : channels;
        if (nch < channels) return;
        for (int ch = 0; ch < nch; ++ch) std::copy (io[ch], io[ch] + n, dry[ch].begin());
        const float* key[2] { kl, kr ? kr : kl };
        Telemetry* tel[2] { telemetry[0].get(), telemetry[1].get() };
        const auto c = controls();
        const auto g = globals();
        if (const int want = std::clamp (choice (oversampling), 0, 3); want != now && fade == 0) { was = now; now = want; fade = fadeLength; }
        if (fade > 0)
        {
            // Both play while one takes over from the other.
            float* old[2] { other[0].data(), other[1].data() };
            for (int ch = 0; ch < nch; ++ch) std::copy (io[ch], io[ch] + n, old[ch]);
            chains[(size_t) was]->process (old, n, kl ? key : nullptr, kl ? 2 : 0, c, c, g, tel);
            chains[(size_t) now]->process (io, n, kl ? key : nullptr, kl ? 2 : 0, c, c, g, tel);
            for (int i = 0; i < n; ++i)
            {
                const float k = (float) fade / (float) fadeLength;
                for (int ch = 0; ch < nch; ++ch) io[ch][i] += k * (old[ch][i] - io[ch][i]);
                if (fade > 0) --fade;
            }
        }
        else chains[(size_t) now]->process (io, n, kl ? key : nullptr, kl ? 2 : 0, c, c, g, tel);
        level (io, nch, n);
        show();
    }

    /// Brings what comes out to the loudness of what went in, and takes that away again for Delta.
    void level (float* const* io, int nch, int n)
    {
        const double follow = 1.0 - std::exp (-1.0 / (0.4 * rate)), glide = 1.0 - std::exp (-1.0 / (0.15 * rate));
        const bool matched = on (autogain), added = on (delta);
        for (int i = 0; i < n; ++i)
        {
            double in = 0, out = 0;
            for (int ch = 0; ch < nch; ++ch) { in += double (dry[ch][(size_t) i]) * dry[ch][(size_t) i]; out += double (io[ch][i]) * io[ch][i]; }
            inPower += follow * (in - inPower); outPower += follow * (out - outPower);
            const bool heard = inPower > 1e-6 && outPower > 1e-9;
            const double want = matched ? (heard ? std::clamp (std::sqrt (inPower / outPower), 0.063, 16.0) : match) : 1.0;
            match += glide * (want - match);
            for (int ch = 0; ch < nch; ++ch)
            {
                io[ch][i] = float (io[ch][i] * match);
                if (added) io[ch][i] -= dry[ch][(size_t) i];
                if (! std::isfinite (io[ch][i])) io[ch][i] = 0.f;
            }
        }
    }

    void show()
    {
        const auto& a = *telemetry[0]; const auto& b = *telemetry[channels > 1 ? 1 : 0];
        auto most = [&] (auto field) { return std::max ((a.*field).load (std::memory_order_relaxed), (b.*field).load (std::memory_order_relaxed)); };
        meters[0] = most (&Telemetry::grDb); meters[1] = most (&Telemetry::tubeDrive); meters[2] = most (&Telemetry::clip);
        for (size_t i = 0; i < 4; ++i) meters[4 + i] = std::max (a.vuTap[i].load (std::memory_order_relaxed), b.vuTap[i].load (std::memory_order_relaxed));
        const std::atomic<float>* rails[] { &a.p15, &a.n15, &a.p25, &a.p45, &a.p75, &a.p150, &a.tubeP };
        for (size_t i = 0; i < 7; ++i) meters[8 + i] = rails[i]->load (std::memory_order_relaxed);
        meters[15] = (float) match;
    }

    int latency() const override { return chains[0] ? chains[0]->latency() : 0; }
};
} // namespace

Guest* newTubeChannel() { return new TubeChannel(); }
