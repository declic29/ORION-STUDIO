// Open Mastering Studio: its chain, and what its processor does around it (compare, meters, monitoring).
#include "guests.h"

#include "open-mastering/MasterChain.h"

#include <algorithm>
#include <atomic>
#include <cmath>
#include <vector>

namespace
{
enum P : size_t
{
    inGain, outGain, bypass, matchBypass, monitor, target,
    eqOn, eqMode, hpOn, hpFreq, hpSlope, lsFreq, lsGain, p1Freq, p1Gain, p1Q, p2Freq, p2Gain, p2Q, p3Freq, p3Gain, p3Q, hsFreq, hsGain, lpOn, lpFreq,
    mbOn, mbXLow, mbXHigh, mbBands, mbLinear = mbBands + 21, mbAutoRel,
    busOn, busThr, busRatio, busAtt, busRel, busMakeup, busMix, busHpf,
    satOn, satType, satDrive, satMix,
    imgOn, imgXLow, imgXHigh, imgLow, imgMid, imgHigh, imgLinear, imgMono, imgMonoFreq, imgSafe,
    limOn, limGain, limCeiling, limRelease, limTP, limStyle,
    ditherBits, ditherShape, Count
};

struct Mastering final : Guest
{
    MasterChain chain;
    msdsp::LoudnessMeter inLoud, outLoud;
    msdsp::Ramp bypassRamp;
    juce::AudioBuffer<float> io { 2, 1 };
    std::vector<float> dryLine[2], dry[2], second;
    std::atomic<bool> restart { false };
    double rate = 48000.0, corrLR = 0, corrLL = 0, corrRR = 0;
    float matchDb = 0.0f, matchGain = 1.0f, monitorFade = 1.0f, hold[5] {};
    int dryPos = 0, latencyNow = 0, monitorMode = 0, monitorWas = 0;

    Mastering() : Guest (Count) {}

    ChainSettings settings() const
    {
        ChainSettings s;
        s.inGain = v (inGain); s.outGain = v (outGain);
        auto& e = s.eq;
        e.on = on (eqOn); e.mode = choice (eqMode); e.hpOn = on (hpOn); e.hpFreq = v (hpFreq); e.hpSlope = choice (hpSlope);
        e.lsFreq = v (lsFreq); e.lsGain = v (lsGain);
        for (size_t k = 0; k < 3; ++k) { e.pf[k] = v (p1Freq + 3 * k); e.pg[k] = v (p1Gain + 3 * k); e.pq[k] = v (p1Q + 3 * k); }
        e.hsFreq = v (hsFreq); e.hsGain = v (hsGain); e.lpOn = on (lpOn); e.lpFreq = v (lpFreq);
        s.mb.on = on (mbOn); s.mb.xLow = v (mbXLow); s.mb.xHigh = v (mbXHigh);
        for (size_t k = 0; k < 3; ++k)
        {
            const size_t at = mbBands + 7 * k;
            s.mb.b[k] = { v (at), v (at + 1), v (at + 2), v (at + 3), v (at + 4), on (at + 5), on (at + 6) };
        }
        s.mb.linear = on (mbLinear); s.mb.autoRelease = on (mbAutoRel);
        s.bus = { on (busOn), v (busThr), v (busRatio), v (busAtt), v (busRel), v (busMakeup), v (busMix), v (busHpf) };
        s.sat = { on (satOn), choice (satType), v (satDrive), v (satMix) };
        s.img = { on (imgOn), v (imgXLow), v (imgXHigh), v (imgLow), v (imgMid), v (imgHigh) };
        s.img.linear = on (imgLinear); s.img.monoBass = on (imgMono); s.img.monoFreq = v (imgMonoFreq); s.img.safe = on (imgSafe);
        s.lim = { on (limOn), v (limGain), v (limCeiling), v (limRelease), on (limTP), choice (limStyle) };
        s.dither = { choice (ditherBits), on (ditherShape) };
        return s;
    }

    void prepare (double r, int, int) override
    {
        rate = r;
        chain.prepare (rate);
        chain.configure (settings());
        latencyNow = chain.getLatency();
        for (int ch = 0; ch < 2; ++ch) { dryLine[ch].assign ((size_t) chain.getMaxLatency() + 1, 0.0f); dry[ch].assign (MasterChain::MaxBlock, 0.0f); }
        second.assign (MasterChain::MaxBlock, 0.0f);
        dryPos = 0;
        bypassRamp.prepare (rate, 30.0); bypassRamp.snap (on (bypass));
        monitorMode = monitorWas = choice (monitor); monitorFade = 1.0f;
        inLoud.measureTruePeak = false;
        inLoud.prepare (rate); outLoud.prepare (rate);
        corrLR = corrLL = corrRR = 0;
        matchDb = 0.0f; matchGain = 1.0f;
    }
    void reset() override
    {
        chain.reset();
        for (auto& l : dryLine) std::fill (l.begin(), l.end(), 0.0f);
    }
    void act (int what) override { if (what == 1) restart.store (true); }
    int latency() const override { return latencyNow; }

    void process (float* l, float* r, const float*, const float*, int frames) override
    {
        for (int at = 0; at < frames; at += MasterChain::MaxBlock)
        {
            const int n = std::min ((int) MasterChain::MaxBlock, frames - at);
            float* right = r != nullptr ? r + at : second.data();
            if (r == nullptr) std::copy (l + at, l + at + n, right);
            part (l + at, right, n);
            if (r == nullptr) for (int i = 0; i < n; ++i) l[at + i] = 0.5f * (l[at + i] + right[i]);
        }
    }

    void part (float* L, float* R, int n)
    {
        for (int i = 0; i < n; ++i) { if (! std::isfinite (L[i])) L[i] = 0.0f; if (! std::isfinite (R[i])) R[i] = 0.0f; }
        if (restart.exchange (false)) { inLoud.resetRequest = true; outLoud.resetRequest = true; }
        const auto s = settings();
        inLoud.process (L, R, n);
        const int size = (int) dryLine[0].size();
        float* side[2] { L, R };
        for (int ch = 0; ch < 2; ++ch)
        {
            int p = dryPos;
            for (int i = 0; i < n; ++i)
            {
                dryLine[ch][(size_t) p] = side[ch][i];
                int from = p - latencyNow; if (from < 0) from += size;
                dry[ch][(size_t) i] = dryLine[ch][(size_t) from];
                if (++p == size) p = 0;
            }
        }
        dryPos = (dryPos + n) % size;
        io.refer (side, 2, n);
        chain.process (io, s);
        latencyNow = chain.getLatency();
        compare (L, R, n);
        measure (L, R, n, s);
        listen (L, R, n);
    }

    /// The sound as it came in, at the loudness of the master.
    void compare (float* L, float* R, int n)
    {
        bypassRamp.target = on (bypass);
        const float to = on (matchBypass) ? msdsp::dbToGain (matchDb) : 1.0f;
        if (! bypassRamp.silent())
        {
            const float step = (to - matchGain) / (float) n;
            for (int i = 0; i < n; ++i)
            {
                const float g = bypassRamp.next();
                matchGain += step;
                L[i] += g * (dry[0][(size_t) i] * matchGain - L[i]);
                R[i] += g * (dry[1][(size_t) i] * matchGain - R[i]);
            }
        }
        matchGain = to;
    }

    void measure (const float* L, const float* R, int n, const ChainSettings& s)
    {
        outLoud.process (L, R, n);
        const float inS = inLoud.shortTerm.load(), outS = outLoud.shortTerm.load();
        if (! on (bypass) && bypassRamp.silent() && inS > -60.0f && outS > -60.0f)
            matchDb += (float) std::min (1.0, n / (0.5 * rate)) * ((outS - inS) - matchDb);
        double lr = 0, ll = 0, rr = 0;
        for (int i = 0; i < n; ++i) { lr += L[i] * R[i]; ll += L[i] * L[i]; rr += R[i] * R[i]; }
        const double k = std::exp (-(double) n / (0.3 * rate));
        corrLR = corrLR * k + lr; corrLL = corrLL * k + ll; corrRR = corrRR * k + rr;
        const double den = std::sqrt (corrLL * corrRR);
        // The reductions fall back slowly, so that a short one is seen.
        const float fall = (float) std::exp (-(double) n / (0.12 * rate));
        const float now[5] { s.mb.on ? chain.mb.grMeter[0].exchange (0.0f) : 0.0f, s.mb.on ? chain.mb.grMeter[1].exchange (0.0f) : 0.0f,
                             s.mb.on ? chain.mb.grMeter[2].exchange (0.0f) : 0.0f, s.bus.on ? chain.bus.grMeter.exchange (0.0f) : 0.0f,
                             chain.lim.grMeter.exchange (0.0f) };
        for (int i = 0; i < 5; ++i) { hold[i] = std::max (now[i], hold[i] * fall); meters[i] = hold[i]; }
        meters[5] = outLoud.integrated; meters[6] = outLoud.momentary; meters[7] = outLoud.shortTerm; meters[8] = outLoud.lra; meters[9] = outLoud.truePeak;
        meters[10] = inS; meters[11] = matchDb; meters[12] = den > 1.0e-9 ? (float) (corrLR / den) : 1.0f; meters[13] = inLoud.integrated;
    }

    static void heard (int mode, float l, float r, float& a, float& b)
    {
        switch (mode)
        {
            case 1: a = b = 0.5f * (l + r); break;
            case 2: a = b = 0.5f * (l - r); break;
            case 3: a = b = l; break;
            case 4: a = b = r; break;
            default: a = l; b = r; break;
        }
    }
    /// Mono, the sides or one channel, for the ears only.
    void listen (float* L, float* R, int n)
    {
        if (const int want = choice (monitor); want != monitorMode && monitorFade >= 1.0f) { monitorWas = monitorMode; monitorMode = want; monitorFade = 0.0f; }
        if (monitorMode == 0 && monitorFade >= 1.0f) return;
        const float step = (float) (1.0 / (0.02 * rate));
        for (int i = 0; i < n; ++i)
        {
            float a, b, c, d;
            heard (monitorMode, L[i], R[i], a, b);
            if (monitorFade < 1.0f)
            {
                heard (monitorWas, L[i], R[i], c, d);
                monitorFade = std::min (1.0f, monitorFade + step);
                a = c + monitorFade * (a - c); b = d + monitorFade * (b - d);
            }
            L[i] = a; R[i] = b;
        }
    }
};
} // namespace

Guest* newMastering() { return new Mastering(); }
