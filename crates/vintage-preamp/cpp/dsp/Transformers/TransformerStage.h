// ORION Vintage Preamp - transformateur pilote par une source, avec un noyau magnetique.
// Une seule inconnue par voie : le courant du fer. L'equation est strictement monotone, la recherche est encadree et bornee.
#pragma once
#include "HysteresisCore.h"
#include <algorithm>
#include <cstdint>
#include <stdexcept>

namespace orion
{
struct StageStats { std::uint64_t steps = 0, iterations = 0, failures = 0; int worstIterations = 0; };

template <int NC, int NV>
class TransformerStage
{
public:
    /** Hors temps reel. dcCurrent : courant continu dans le primaire, au repos. */
    void prepare (const Circuit& ckt, double rate, double dcCurrent = 0.0)
    {
        if ((int) ckt.reactances.size() != NC || (int) ckt.variables.size() != NV || ckt.sources.size() != 1 || ckt.cores.size() != 1
            || ! ckt.bjts.empty() || ! ckt.probes.empty())
            throw std::invalid_argument ("ORION : dimensions du transformateur incoherentes");
        const auto m = computeMatrices (ckt, 1.0 / rate);
        for (int c = 0; c < COLS; ++c) for (int r = 0; r < ROWS; ++r) base[c][r] = live[c][r] = m.at (r, c);
        for (int i = 0; i < NC; ++i) { g[i] = m.conductance[(size_t) i]; sign[i] = ckt.reactances[(size_t) i].inductor ? -1.0 : 1.0; }
        for (int i = 0; i < NV; ++i) nominal[i] = ckt.variables[(size_t) i].nominalSiemens;
        model = ckt.cores[0].m; w = 2.0 * rate; dc = dcCurrent;
        reset();
    }

    void reset() { for (int i = 0; i < NC; ++i) rv[i] = ri[i] = F64x2 (0.0); core.prepare (model, dc); previous = core.current; }

    void setVariables (const double* siemens)
    {
        for (int c = 0; c < COLS; ++c) for (int r = 0; r < ROWS; ++r) live[c][r] = base[c][r];
        for (int k = 0; k < NV; ++k)
        {
            const int row = OBS + k, col = NC + 2 + k;
            const double dg = siemens[k] - nominal[k], f = dg / (1.0 + dg * live[col][row]);
            double resp[ROWS]; for (int r = 0; r < ROWS; ++r) resp[r] = live[col][r];
            for (int c = 0; c < COLS; ++c) { const double s = f * live[c][row]; for (int r = 0; r < ROWS; ++r) live[c][r] -= s * resp[r]; }
        }
    }

    F64x2 process (F64x2 x)
    {
        F64x2 z[NC > 0 ? NC : 1], obs[OBS];
        for (int i = 0; i < NC; ++i) z[i] = (rv[i] * F64x2 (g[i]) + ri[i]) * F64x2 (sign[i]);
        for (int r = 0; r < OBS; ++r) obs[r] = x * F64x2 (live[NC][r]);
        for (int c = 0; c < NC; ++c) for (int r = 0; r < OBS; ++r) obs[r] = madd (F64x2 (live[c][r]), z[c], obs[r]);
        const F64x2 cur = solve (obs[0]);
        for (int r = 1; r < OBS; ++r) obs[r] = madd (F64x2 (live[NC + 1][r]), cur, obs[r]);
        for (int k = 0; k < NC; ++k) { const F64x2 v = obs[1 + k]; ri[k] = v * F64x2 (g[k]) - z[k]; rv[k] = v; }
        return obs[1 + NC];
    }

    StageStats stats;
    HysteresisCore core;

private:
    static constexpr int OBS = 1 + NC + 1, ROWS = OBS + NV, COLS = NC + 1 + 1 + NV, kNewton = 16, kMaxIterations = 80;
    alignas (16) double base[COLS][ROWS], live[COLS][ROWS];
    double g[NC > 0 ? NC : 1], sign[NC > 0 ? NC : 1], nominal[NV > 0 ? NV : 1], w = 0.0, dc = 0.0;
    CoreModel model {}; F64x2 rv[NC > 0 ? NC : 1], ri[NC > 0 ? NC : 1], previous;

    /** Courant total du primaire (fer et entrefer). p : tension du noyau sans ce courant. */
    F64x2 solve (F64x2 p)
    {
        const F64x2 M (live[NC + 1][0]), W (w), invGap (model.gapInductance > 0.0 ? 1.0 / model.gapInductance : 0.0), one (1.0);
        // borne physique du courant : toute la tension disponible sur la resistance vue par le noyau
        const F64x2 bound = (vabs (p) + vabs (core.voltage) + W * (vabs (core.flux) + F64x2 (model.fluxSat))) / vabs (M) + vabs (core.current) + F64x2 (model.shapeCurrent);
        const F64x2 tol (1.0e-7 * model.shapeCurrent);
        F64x2 lo = -bound, hi = bound, u = core.current + (core.current - previous), total; HysteresisCore::Trial trial; bool known = false;
        ++stats.steps; int n = 0;
        for (; n < kMaxIterations; ++n)
        {
            const auto t = core.evaluate (u);
            total = u + t.flux * invGap;
            const F64x2 f = p + M * total - (W * (t.flux - core.flux) - core.voltage), df = W * t.slope - M * (one + t.slope * invGap);
            const auto below = f > F64x2 (0.0); // la solution est au-dessus de u
            lo = select (below, u, lo); hi = select (below, hi, u);
            F64x2 next = u + f / df;
            const auto inside = (lo <= next) & (next <= hi);
            const F64x2 mid = (lo + hi) * F64x2 (0.5);
            next = select (inside, next, mid);
            if (n >= kNewton) next = mid; // au-dela, dichotomie pure : fin certaine
            const F64x2 step = next - u;
            u = next;
            if (hmax (vabs (step)) < hmax (vmax (tol, vabs (u) * F64x2 (1.0e-13)))) { total += step * (one + t.slope * invGap); ++n; known = hmax (vabs (step)) < 1.0e-6 * model.shapeCurrent; trial = t.moved (step); break; } // ecart restant quadratique
        }
        stats.iterations += (std::uint64_t) n; stats.worstIterations = std::max (stats.worstIterations, n);
        if (n >= kMaxIterations) ++stats.failures;
        previous = core.current;
        core.commit (u, W, known ? &trial : nullptr); // noyau deja calcule en ce point
        return total;
    }
};
} // namespace orion
