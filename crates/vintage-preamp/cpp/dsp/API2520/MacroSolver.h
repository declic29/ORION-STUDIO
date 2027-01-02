// ORION Vintage Preamp - resolution temps reel d'un circuit lineaire autour d'un 2520 en modele externe.
// Le courant de l'etage de gain et celui de l'ecreteur arrivent au meme noeud : une seule inconnue par voie.
// L'equation est strictement croissante, donc la solution est unique ; la recherche est encadree et bornee.
#pragma once
#include "../Common/Circuit.h"
#include "../Common/Simd.h"
#include <algorithm>
#include <cstdint>
#include <stdexcept>

namespace orion
{
/** Modele externe du 2520. Le schema interne n'est pas documente. */
struct OpAmpModel
{
    double transconductance; // S, fixe le produit gain-bande avec la capacite interne
    double maxCurrent;       // A, fixe la vitesse de balayage
    double clampVolts;       // V, limite de la tension de sortie
    double clampSoftness;    // V, arrondi de cette limite
    double evenLoad;         // S, courant pair absorbe par l'etage de sortie : source de l'harmonique 2
    double oddLoad;          // S, conductance ajoutee a fort niveau, nulle au repos : source de l'harmonique 3
    double loadKnee;         // V, tension ou ces courants cessent de croitre comme un polynome
};

struct MacroStats { std::uint64_t steps = 0, iterations = 0, failures = 0; int worstIterations = 0; };

template <int NC, int NV>
class MacroSolver
{
public:
    /** Hors temps reel. Sonde 0 : entree differentielle, courant vers le noeud de gain. Sonde 1 : tension de ce noeud. */
    void prepare (const Circuit& ckt, const OpAmpModel& model, double rate)
    {
        if ((int) ckt.reactances.size() != NC || (int) ckt.variables.size() != NV || ckt.sources.size() != 1 || ckt.probes.size() != 2
            || ! ckt.bjts.empty() || ! ckt.cores.empty())
            throw std::invalid_argument ("ORION : dimensions du circuit 2520 incoherentes");
        const auto m = computeMatrices (ckt, 1.0 / rate);
        for (int c = 0; c < COLS; ++c) for (int r = 0; r < ROWS; ++r) base[c][r] = live[c][r] = m.at (r, c);
        for (int i = 0; i < NC; ++i) { g[i] = m.conductance[(size_t) i]; sign[i] = ckt.reactances[(size_t) i].inductor ? -1.0 : 1.0; }
        for (int i = 0; i < NV; ++i) nominal[i] = ckt.variables[(size_t) i].nominalSiemens;
        op = model;
        if (! (base[GAIN][0] < 0.0 && base[GAIN][1] > 0.0)) throw std::invalid_argument ("ORION : contre-reaction du 2520 absente");
        reset();
    }

    void reset() { for (int i = 0; i < NC; ++i) rv[i] = ri[i] = F64x2 (0.0); }

    /** Change les conductances variables : cout borne, utilisable dans le thread audio. */
    void setVariables (const double* siemens)
    {
        for (int c = 0; c < COLS; ++c) for (int r = 0; r < ROWS; ++r) live[c][r] = base[c][r];
        for (int k = 0; k < NV; ++k)
        {
            const int row = OBS + k, col = NC + 3 + k;
            const double dg = siemens[k] - nominal[k], f = dg / (1.0 + dg * live[col][row]);
            double resp[ROWS]; for (int r = 0; r < ROWS; ++r) resp[r] = live[col][r];
            for (int c = 0; c < COLS; ++c) { const double s = f * live[c][row]; for (int r = 0; r < ROWS; ++r) live[c][r] -= s * resp[r]; }
        }
    }

    F64x2 process (F64x2 x)
    {
        F64x2 z[NC], obs[OBS];
        for (int i = 0; i < NC; ++i) z[i] = (rv[i] * F64x2 (g[i]) + ri[i]) * F64x2 (sign[i]);
        for (int r = 0; r < OBS; ++r) obs[r] = x * F64x2 (live[NC][r]);
        for (int c = 0; c < NC; ++c) for (int r = 0; r < OBS; ++r) obs[r] = madd (F64x2 (live[c][r]), z[c], obs[r]);
        const F64x2 i = solve (obs[0], obs[1]);
        for (int r = 2; r < OBS; ++r) obs[r] = madd (F64x2 (live[GAIN][r]), i, obs[r]);
        for (int k = 0; k < NC; ++k) { const F64x2 v = obs[2 + k]; ri[k] = v * F64x2 (g[k]) - z[k]; rv[k] = v; }
        return obs[2 + NC];
    }

    MacroStats stats;

private:
    static constexpr int kNewton = 14, kMaxIterations = 54; // 40 divisions par deux suffisent pour tout l'encadrement
    static constexpr int OBS = 2 + NC + 1, ROWS = OBS + NV, COLS = NC + 1 + 2 + NV, GAIN = NC + 1;
    alignas (16) double base[COLS][ROWS], live[COLS][ROWS];
    double g[NC], sign[NC], nominal[NV]; OpAmpModel op {};
    F64x2 rv[NC], ri[NC];

    /** Courant net entrant dans le noeud de gain. p0, p1 : tensions sans ce courant. */
    F64x2 solve (F64x2 p0, F64x2 p1)
    {
        const double K0 = live[GAIN][0], K1 = live[GAIN][1], im = op.maxCurrent, gm = op.transconductance;
        const F64x2 one (1.0), invK (1.0 / K1), slope (K0 / K1), imax (im), invS (1.0 / op.clampSoftness), vc (op.clampVolts), knee2 (op.loadKnee * op.loadKnee);
        F64x2 hi (op.clampVolts + 5.0 * op.clampSoftness), lo = -hi;
        // depart : solution sans ecretage
        F64x2 i = p0 * F64x2 (gm / (1.0 - gm * K0));
        i = vmin (vmax (i, -imax), imax);
        const F64x2 knee (op.clampVolts);
        F64x2 v = vmin (vmax (p1 + i * F64x2 (K1), -knee), knee);
        ++stats.steps;
        int n = 0;
        for (; n < kMaxIterations; ++n)
        {
            i = (v - p1) * invK;
            const F64x2 q = (p0 + (v - p1) * slope) * F64x2 (gm / im), d = one / (one + q * q), root = vsqrt (d);
            const F64x4 both = vexp (F64x4 ((v - vc) * invS, (-v - vc) * invS)); const F64x2 up = both.low(), dn = both.high();
            // charge non lineaire du noeud de gain par l'etage de sortie ; rapportee a l'entree, elle suit le gain en boucle fermee
            const F64x2 r2 = v * v + knee2, rt = vsqrt (r2), loading = F64x2 (op.evenLoad) * (rt - F64x2 (op.loadKnee)) + F64x2 (op.oddLoad) * v * (one - F64x2 (op.loadKnee) / rt);
            const F64x2 loadSlope = F64x2 (op.evenLoad) * v / rt + F64x2 (op.oddLoad) * (one - F64x2 (op.loadKnee) * knee2 / (r2 * rt));
            const F64x2 f = i - imax * q * root + imax * (up - dn) + loading;
            const F64x2 df = invK - F64x2 (gm) * slope * d * root + imax * invS * (up + dn) + loadSlope;
            const auto over = f > F64x2 (0.0);
            hi = select (over, v, hi); lo = select (over, lo, v);
            F64x2 next = v - f / df;
            const auto inside = (lo <= next) & (next <= hi);
            const F64x2 mid = (lo + hi) * F64x2 (0.5);
            next = select (inside, next, mid);
            // fini quand le pas de Newton ou l'encadrement est negligeable
            if (hmax (vmin (vabs (next - v), hi - lo)) < 1.0e-9) { v = next; ++n; break; }
            v = n < kNewton ? next : mid; // au-dela, dichotomie pure : fin certaine
        }
        stats.iterations += (std::uint64_t) n; stats.worstIterations = std::max (stats.worstIterations, n);
        if (n >= kMaxIterations) ++stats.failures;
        return (v - p1) * invK;
    }
};
} // namespace orion
