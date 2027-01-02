// ORION Vintage Preamp - surechantillonnage x1 a x8, filtres demi-bande a phase lineaire, latence entiere.
#pragma once
#include "Simd.h"
#include <cstring>

namespace orion
{
class HalfbandStage
{
public:
    /** quarter = m : filtre de longueur 4m+3, attenuation en dB. Calcule les coefficients. */
    void prepare (int quarter, double attenuation)
    {
        m = quarter; taps = 2 * m + 2;
        const double beta = 0.1102 * (attenuation - 8.7); const int c = 2 * m + 1;
        double sum = 0.0;
        for (int k = 0; k < taps; ++k)
        {
            const double n = 2 * k - c, r = n / (c + 1.0);
            coef[k] = std::sin (1.5707963267948966 * n) / (3.141592653589793 * n) * bessel (beta * std::sqrt (1.0 - r * r)) / bessel (beta);
            sum += coef[k];
        }
        for (int k = 0; k < taps; ++k) { coef[k] *= 0.5 / sum; twice[2 * k] = twice[2 * k + 1] = coef[k]; } // gain unite en continu
        reset();
    }
    void reset() { for (auto& x : up) x = F64x2(); for (auto& x : dnA) x = F64x2(); for (auto& x : dnB) x = F64x2(); pos = 0; dpos = 0; }
    int delay() const { return 2 * m + 1; } // aller-retour, au rythme d'entree de l'etage

    void upsample (F64x2 x, F64x2& a, F64x2& b)
    {
        pos = (pos == 0 ? taps : pos) - 1; up[pos] = up[pos + taps] = x;
        a = fir (up + pos) * F64x2 (2.0); b = up[pos + m];
    }
    F64x2 downsample (F64x2 a, F64x2 b)
    {
        dpos = (dpos == 0 ? taps : dpos) - 1; dnA[dpos] = dnA[dpos + taps] = a; dnB[dpos] = dnB[dpos + taps] = b;
        return fir (dnA + dpos) + dnB[dpos + m + 1] * F64x2 (0.5);
    }
private:
    static constexpr int kMax = 80;
    int m = 0, taps = 0, pos = 0, dpos = 0; double coef[kMax], twice[2 * kMax];
    F64x2 up[2 * kMax], dnA[2 * kMax], dnB[2 * kMax];
    F64x2 fir (const F64x2* x) const
    {
        F64x2 t = (x[0] + x[taps - 1]) * F64x2 (coef[0]); F64x4 s (0.0); int k = 1; for (; k + 1 < taps / 2; k += 2) s = madd (F64x4::load (x + k) + F64x4::load (x + taps - 2 - k).swapped(), F64x4::load (twice + 2 * k), s);
        t += s.low() + s.high(); if (k < taps / 2) t = madd (x[k] + x[taps - 1 - k], F64x2 (coef[k]), t); return t;
    }
    static double bessel (double x) { double s = 1.0, t = 1.0; for (int k = 1; k < 60; ++k) { t *= (x / (2.0 * k)) * (x / (2.0 * k)); s += t; } return s; }
};

class Oversampler
{
public:
    /** factor : 1, 2, 4 ou 8. */
    void prepare (double sampleRate, int factor)
    {
        stages = factor == 8 ? 3 : factor == 4 ? 2 : factor == 2 ? 1 : 0;
        int total = 0; // latence x 4, en echantillons d'entree
        double rate = sampleRate;
        for (int s = 0; s < stages; ++s, rate *= 2.0)
        {
            // bande utile jusqu'a 20 kHz ; transition plus douce quand la frequence monte
            stage[s].prepare (rate < 60000.0 ? 34 : rate < 120000.0 ? 7 : rate < 250000.0 ? 4 : 3, 100.0);
            pad[s] = (1 << s) - 1 == 0 ? 0 : ((1 << s) - stage[s].delay() % (1 << s)) % (1 << s);
            total += (stage[s].delay() + pad[s]) * 4 >> s;
        }
        latencySamples = total / 4; reset();
    }
    void reset() { for (auto& s : stage) s.reset(); for (auto& d : padBuf) for (auto& x : d) x = F64x2(); for (auto& p : padPos) p = 0; }
    int latency() const { return latencySamples; }
    int factor() const { return 1 << stages; }

    /** f est appelee factor() fois. */
    template <class Fn> F64x2 process (F64x2 x, Fn&& f) { return run<0> (x, f); }
private:
    int stages = 0, latencySamples = 0, pad[3] {}, padPos[3] {};
    HalfbandStage stage[3]; F64x2 padBuf[3][4];
    template <int S, class Fn> F64x2 run (F64x2 x, Fn& f)
    {
        if constexpr (S == 3) return f (x);
        else
        {
            if (S >= stages) return f (x);
            if (pad[S] > 0) { F64x2& slot = padBuf[S][padPos[S]]; const F64x2 old = slot; slot = x; x = old; padPos[S] = (padPos[S] + 1) % pad[S]; }
            F64x2 a, b; stage[S].upsample (x, a, b);
            a = run<S + 1> (a, f); b = run<S + 1> (b, f);
            return stage[S].downsample (a, b);
        }
    }
};
} // namespace orion
