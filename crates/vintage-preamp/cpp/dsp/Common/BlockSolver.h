// ORION Vintage Preamp - resolution temps reel d'un bloc : NB transistors, 1 noyau, NC reactances, NS sources, NV elements variables.
// Aucune allocation, aucun verrou. Deux voies simultanees.
#pragma once
#include "../Transformers/HysteresisCore.h"
#include <algorithm>
#include <cstdint>
#include <stdexcept>

namespace orion
{
struct SolverStats
{
    std::uint64_t steps = 0, iterations = 0, fineSteps = 0, lightSteps = 0, rescues = 0, failures = 0;
    int worstIterations = 0; // pire cas pour un echantillon interne
};

template <int NB, int NC, int NS, int NV>
class BlockSolver
{
public:
    static constexpr int NP = 2 * NB + 1, K = 2 * NB;
    static constexpr int ROWS = NP + NC + 1 + NV, COLS = NC + NS + NP + NV, OBS = NP + NC + 1;
    static constexpr int ROWS2 = (ROWS + 1) & ~1, OBS2 = (OBS + 1) & ~1, NP2 = (NP + 1) & ~1, PO = OBS2 / 2, PN = NP2 / 2; // longueurs paires pour le calcul par quatre
    static constexpr int kHold = 4; // echantillons calcules finement apres la fin de la saturation

    /** Hors temps reel. */
    /** iterationBudget : nombre moyen d'iterations tolere par echantillon interne avant de reduire les sous-pas ; 0 = jamais. */
    void prepare (const Circuit& ckt, double rate, int fineSubsteps = 4, double iterationBudget = 0.0)
    {
        budget = iterationBudget;
        // Pas local divise pendant la saturation. Niveau 0 : pas normal ; 1 : demande ; 2 et 3 : allegements du limiteur de calcul.
        div[0] = 1; div[1] = std::min (std::max (fineSubsteps, 1), 8); div[2] = std::min (div[1], 2); div[3] = div[2]; // jamais un seul pas : 10 dB d'erreur en plus et de nombreux secours
        if ((int) ckt.bjts.size() != NB || ckt.cores.size() != 1 || (int) ckt.reactances.size() != NC
            || (int) ckt.sources.size() != NS || (int) ckt.variables.size() != NV)
            throw std::invalid_argument ("ORION : dimensions du bloc incoherentes");
        for (int r = 0; r < kLevels; ++r)
        {
            const double T = 1.0 / (rate * div[r]);
            const auto m = computeMatrices (ckt, T);
            for (int c = 0; c < COLS; ++c) for (int i = 0; i < ROWS; ++i) base[r].m[c][i] = m.at (i, c);
            for (int i = 0; i < NC; ++i) base[r].g[i] = m.conductance[(size_t) i];
            base[r].twoOverT = 2.0 / T;
            live[r] = base[r]; live[r].duplicate();
        }
        for (int i = 0; i < NC; ++i) sign[i] = ckt.reactances[(size_t) i].inductor ? -1.0 : 1.0;
        for (int i = 0; i < NV; ++i) nominal[i] = ckt.variables[(size_t) i].nominalSiemens;
        for (int i = 0; i < NS; ++i) dcSource[i] = ckt.sources[(size_t) i].dc;
        for (int b = 0; b < NB; ++b) bjt[b] = ckt.bjts[(size_t) b].m;
        coreModel = ckt.cores[0].m;
        rest = solveDc (ckt);
        if (! rest.converged) throw std::runtime_error ("ORION : point de repos introuvable");
        reset();
    }

    void reset()
    {
        for (int i = 0; i < NC; ++i) { rv[i] = F64x2 (rest.reactanceV[(size_t) i]); ri[i] = F64x2 (rest.reactanceI[(size_t) i]); }
        core.prepare (coreModel, rest.ports[(size_t) K]);
        for (int i = 0; i < K; ++i) u[i] = uPrev[i] = F64x2 (rest.ports[(size_t) i]);
        u[K] = uPrev[K] = core.current;
        for (int b = 0; b < NB; ++b) { q0[b] = charge (b, u[2 * b]); iq0[b] = F64x2 (0.0); }
        xPrev = F64x2 (0.0); history = 0; hold = 0; level = 1; tick = 0; load = 0.0;
        }

    double restOutput() const { return rest.output; }
    const DcState& restState() const { return rest; }

    /** Change les conductances variables : cout borne, utilisable dans le thread audio. */
    void setVariables (const double* siemens)
    {
        for (int r = 0; r < kLevels; ++r)
        {
            live[r] = base[r];
            auto& M = live[r].m;
            for (int k = 0; k < NV; ++k)
            {
                const int row = OBS + k, col = NC + NS + NP + k;
                const double dg = siemens[k] - nominal[k], f = dg / (1.0 + dg * M[col][row]);
                double resp[ROWS];
                for (int i = 0; i < ROWS; ++i) resp[i] = M[col][i];
                for (int c = 0; c < COLS; ++c) { const double s = f * M[c][row]; for (int i = 0; i < ROWS; ++i) M[c][i] -= s * resp[i]; }
            }
            live[r].duplicate();
        }
    }

    /** Un echantillon interne. x : tension de la premiere source. */
    F64x2 process (F64x2 x)
    {
        int it = 0; F64x2 y;
        ++stats.steps;
        if (hold == 0)
        {
            bool clipped = false;
            if (solve (x, 0, it, clipped, 12) && ! clipped) { y = commit (0); finish (it); xPrev = x; return y; }
            restore();
            hold = kHold;
        }
        const int lv = level;
        ++stats.fineSteps; if (lv > 1) ++stats.lightSteps;
        bool any = false;
        for (int s = 1; s <= div[lv]; ++s)
        {
            const F64x2 xs = xPrev + (x - xPrev) * F64x2 ((double) s / div[lv]);
            bool clipped = false;
            if (! solve (xs, lv, it, clipped, 40)) rescue (it, lv);
            any = any || clipped;
            y = commit (lv);
        }
        hold = any ? kHold : hold - 1;
        xPrev = x; finish (it);
        return y;
    }

    SolverStats stats;
    HysteresisCore core;

private:
    struct Matrices
    {
        alignas (16) double m[COLS][ROWS]; double g[NC]; double twoOverT; alignas (32) double twice[NC + NS + NP][2 * ROWS2];
        void duplicate() { for (int c = 0; c < NC + NS + NP; ++c) for (int r = 0; r < ROWS2; ++r) twice[c][2 * r] = twice[c][2 * r + 1] = r < ROWS ? m[c][r] : 0.0; }
    };
    static constexpr int kLevels = 4;
    Matrices base[kLevels], live[kLevels];
    double sign[NC], nominal[NV > 0 ? NV : 1], dcSource[NS];
    BjtModel bjt[NB]; CoreModel coreModel {}; DcState rest;
    F64x2 rv[NC], ri[NC], z[NC], obs[OBS2], u[NP], uPrev[NP], uPrev2[NP], uSave[NP], cur[NP], ex[K], q0[NB], iq0[NB], xPrev;
    HysteresisCore::Trial trial; bool trialValid = false, exValid = false; int history = 0, hold = 0, div[kLevels] {}, level = 1, tick = 0; double budget = 0.0, load = 0.0;

    void finish (int it)
    {
        stats.iterations += (std::uint64_t) it; stats.worstIterations = std::max (stats.worstIterations, it);
        load += (it - load) * (1.0 / 128.0);
        if (++tick >= 32)
        {
            tick = 0; // decision fondee sur un compte d'iterations, pas sur l'horloge : resultat reproductible
            if (budget > 0.0 && load > budget && level < 3) ++level;
            else if (load < 0.4 * budget && level > 1) --level;
        }
    }

    static F64x2 expo (F64x2 v) // prolongee lineairement au-dela de 42 VT
    {
        const F64x2 x = v * F64x2 (1.0 / kThermalVoltage), lim (42.0);
        return vexp (vmin (x, lim)) * (F64x2 (1.0) + vmax (x - lim, F64x2 (0.0)));
    }
    static F64x4 expo (F64x4 v) { const F64x4 x = v * F64x4 (1.0 / kThermalVoltage), lim (42.0); return vexp (vmin (x, lim)) * (F64x4 (1.0) + vmax (x - lim, F64x4 (0.0))); }
    /** Trapezes au pas normal ; Euler implicite au pas fin, sinon le courant de charge d'une jonction bloquee oscille sans fin. */
    double chargeRate (int rate) const { return live[rate].twoOverT * (rate == 0 ? 1.0 : 0.5); }
    F64x2 charge (int b, F64x2 vbe) const { return expo (vbe) * F64x2 (bjt[b].transitTime * bjt[b].is); }

    /** Courants des jonctions et derivees. Ne traite pas le noyau. */
    void currents (const F64x2* v, F64x2 (*d)[4], int rate)
    {
        const double w = chargeRate (rate);
        const F64x2 memory (rate == 0 ? 1.0 : 0.0);
        for (int b = 0; b < K; b += 2) { const F64x4 e = expo (F64x4 (v[b], v[b + 1])); ex[b] = e.low(); ex[b + 1] = e.high(); }
        for (int b = 0; b < NB; ++b)
        {
            const auto& m = bjt[b];
            const F64x2 vc = v[2 * b + 1], ee = ex[2 * b], ec = ex[2 * b + 1], is (m.is), one (1.0);
            const F64x2 ea = one - vc * F64x2 (1.0 / m.earlyV), t = is * (ee - ec), ict = t * ea, te = t * F64x2 (1.0 / m.earlyV);
            const F64x2 ge = ee * F64x2 (m.is / kThermalVoltage), gc = ec * F64x2 (m.is / kThermalVoltage);
            const double tc = m.transitTime * w; // courant de charge de diffusion
            cur[2 * b] = (ee - one) * F64x2 (m.is / m.betaF) + ict + (ee * F64x2 (m.is * m.transitTime) - q0[b]) * F64x2 (w) - iq0[b] * memory;
            cur[2 * b + 1] = (ec - one) * F64x2 (m.is / m.betaR) - ict;
            d[b][0] = ge * F64x2 (1.0 / m.betaF + tc) + ge * ea; d[b][1] = -(gc * ea) - te;
            d[b][2] = -(ge * ea); d[b][3] = gc * F64x2 (1.0 / m.betaR) + gc * ea + te;
        }
    }

    /** Partie lineaire, puis Newton. Renvoie false sans convergence. */
    bool solve (F64x2 x, int rate, int& it, bool& clipped, int maxIt)
    {
        const auto& M = live[rate];
        for (int i = 0; i < NC; ++i) z[i] = (rv[i] * F64x2 (M.g[i]) + ri[i]) * F64x2 (sign[i]);
        F64x4 o[PO]; for (int r = 0; r < PO; ++r) o[r] = F64x4::load (M.twice[NC] + 4 * r) * F64x4 (x);
        for (int k = 1; k < NS; ++k) addColumn<PO> (o, M.twice[NC + k], F64x2 (dcSource[k]));
        for (int c = 0; c < NC; ++c) addColumn<PO> (o, M.twice[c], z[c]);
        for (int r = 0; r < PO; ++r) o[r].store (obs + 2 * r);
        // Prediction. Au pas normal, parabole par les trois derniers points : une seule iteration suffit le plus souvent.
        const bool smooth = rate == 0 && history >= 2;
        for (int i = 0; i < NP; ++i)
        {
            uSave[i] = u[i];
            const F64x2 lim (i < K && (i & 1) == 0 ? 0.02 : 1.0e9), d1 = u[i] - uPrev[i], g = smooth ? d1 + (d1 - (uPrev[i] - uPrev2[i])) : d1;
            u[i] += vmin (vmax (g, -lim), lim);
            if (i < K && (i & 1)) u[i] = vmin (u[i], vmax (uSave[i], F64x2 (0.0)) + F64x2 (0.02)); // un collecteur suit librement tant que sa jonction reste bloquee
        }
        exValid = trialValid = false; const bool ok = newton (obs, rate, it, maxIt);
        if (ok) { clipped = isClipped(); }
        return ok;
    }

    void restore() { exValid = trialValid = false; for (int i = 0; i < NP; ++i) u[i] = uSave[i]; }

    /** Ecart des equations au point u. */
    void residual (F64x2* R, int rate)
    {
        F64x2 d[NB][4]; currents (u, d, rate);
        const auto t = core.evaluate (u[K]); cur[K] = u[K] + gapCurrent (t.flux);
        const F64x2 vCore = F64x2 (live[rate].twoOverT) * (t.flux - core.flux) - core.voltage;
        for (int a = 0; a < NP; ++a)
        {
            F64x2 s = obs[a] - (a < K ? u[a] : vCore);
            for (int b = 0; b < NP; ++b) s = madd (F64x2 (live[rate].m[NC + NS + b][a]), cur[b], s);
            R[a] = s;
        }
    }

    /** Secours : l'ecart initial est resorbe progressivement, avec un pas adapte. Nombre d'essais borne. */
    void rescue (int& it, int lv)
    {
        ++stats.rescues;
        F64x2 R0[NP], good[NP];
        for (int start = 0; start < 2; ++start) // depart : dernier etat connu, puis point de repos du circuit
        {
            restore();
            if (start == 1) for (int i = 0; i < K; ++i) u[i] = F64x2 (rest.ports[(size_t) i]);
            residual (R0, lv);
            double done = 0.0, step = 0.25;
            for (int tries = 0; tries < 40; ++tries)
            {
                const double next = std::min (1.0, done + step);
                F64x2 p[NP]; for (int i = 0; i < NP; ++i) { good[i] = u[i]; p[i] = obs[i] - R0[i] * F64x2 (1.0 - next); }
                if (newton (p, lv, it, 20)) { done = next; step *= 2.0; if (done >= 1.0) return; }
                else { for (int i = 0; i < NP; ++i) u[i] = good[i]; step *= 0.25; }
            }
        }
        ++stats.failures; // derniere solution valable conservee
        restore(); residual (R0, lv);
    }

    F64x2 gapCurrent (F64x2 flux) const { return coreModel.gapInductance > 0.0 ? flux * F64x2 (1.0 / coreModel.gapInductance) : F64x2 (0.0); }

    bool isClipped() const
    {
        F64x2 hi (-100.0), lo (100.0);
        for (int b = 0; b < NB; ++b) { lo = vmin (lo, u[2 * b]); hi = vmax (hi, u[2 * b + 1]); }
        return maskBits ((hi > F64x2 (0.3)) | (lo < F64x2 (0.45))) != 0;
    }

    bool newton (const F64x2* p, int rate, int& it, int maxIt)
    {
        const auto& M = live[rate];
        constexpr int PC = NC + NS; // premiere colonne des courants de jonction (signe oppose a K)
        for (int n = 0; n < maxIt; ++n)
        {
            ++it;
            F64x2 d[NB][4]; F64x4 J[NP][PN], f[PN]; // J par colonnes, lignes groupees par deux
            const auto at = [] (const F64x4* v, int row) { return (row & 1) ? v[row >> 1].high() : v[row >> 1].low(); };
            currents (u, d, rate);
            const auto t = core.evaluate (u[K]);
            const F64x2 zero2 (0.0), one2 (1.0), w (M.twoOverT), vCore = w * (t.flux - core.flux) - core.voltage, dv = w * t.slope;
            cur[K] = u[K] + gapCurrent (t.flux);
            const F64x2 dc = one2 + gapCurrent (t.slope); const F64x4 zero (0.0);
            for (int a = 0; a < K; a += 2) f[a / 2] = F64x4 (p[a] - u[a], p[a + 1] - u[a + 1]);
            f[PN - 1] = F64x4 (p[K] - vCore, zero2); // K est pair : le noyau occupe la derniere paire
            for (int b = 0; b < NP; ++b) addColumn<PN> (f, M.twice[PC + b], cur[b]);
            for (int b = 0; b < NB; ++b)
            {
                const double* c0 = M.twice[PC + 2 * b]; const double* c1 = M.twice[PC + 2 * b + 1]; const F64x4 d0 (d[b][0]), d1 (d[b][1]), d2 (d[b][2]), d3 (d[b][3]);
                for (int a = 0; a < PN; ++a) { const F64x4 k0 = F64x4::load (c0 + 4 * a), k1 = F64x4::load (c1 + 4 * a); J[2 * b][a] = nmadd (k0, d0, nmadd (k1, d2, zero)); J[2 * b + 1][a] = nmadd (k0, d1, nmadd (k1, d3, zero)); }
                J[2 * b][b] = J[2 * b][b] + F64x4 (one2, zero2); J[2 * b + 1][b] = J[2 * b + 1][b] + F64x4 (zero2, one2);
            }
            { const F64x4 k (dc); for (int a = 0; a < PN; ++a) J[K][a] = nmadd (F64x4::load (M.twice[PC + K] + 4 * a), k, zero); J[K][PN - 1] = J[K][PN - 1] + F64x4 (dv, zero2); }
            F64x2 inv[NP], F[NP];
            for (int k = 0; k < NP; ++k) // elimination : les lignes deja traitees recoivent un facteur nul
            {
                inv[k] = one2 / at (J[k], k); if (k == NP - 1) break;
                const int first = (k + 1) >> 1; const F64x4 wide (inv[k]); F64x4 l[PN]; for (int a = first; a < PN; ++a) l[a] = J[k][a] * wide;
                if ((k & 1) == 0) l[first] = F64x4 (zero2, l[first].high());
                for (int b = k + 1; b < NP; ++b) { const F64x4 top (at (J[b], k)); for (int a = first; a < PN; ++a) J[b][a] = nmadd (l[a], top, J[b][a]); }
                const F64x4 top (at (f, k)); for (int a = first; a < PN; ++a) f[a] = nmadd (l[a], top, f[a]);
            }
            for (int k = NP - 1; k >= 0; --k) { F[k] = at (f, k) * inv[k]; const F64x4 x (F[k]); for (int a = 0; 2 * a < k; ++a) f[a] = nmadd (J[k][a], x, f[a]); }

            F64x2 err (0.0);
            for (int a = 0; a < K; ++a)
            {
                err = vmax (err, vabs (F[a]));
                F64x2 dx = vmax (F[a], F64x2 (-5.0));
                const int hot = maskBits (((u[a] + dx) > F64x2 (0.5)) & (dx > F64x2 (2.0 * kThermalVoltage)));
                if (hot) for (int l = 0; l < 2; ++l) if (hot & (1 << l))
                    dx.set (l, std::min (0.2, u[a].get (l) > 0.0 ? kThermalVoltage * std::log1p (dx.get (l) / kThermalVoltage) : 0.5));
                F[a] = dx; u[a] += dx;
            }
            err = vmax (err, vabs (F[K]) * F64x2 (10.0)); u[K] += F[K];
            const double e = hmax (err);
            if (! (e < 1.0e30)) return false;
            if (e < 3.0e-5) // correction lineaire finale : l'erreur restante est quadratique
            {
                for (int b = 0; b < NB; ++b)
                {
                    const F64x2 a = F[2 * b], c = F[2 * b + 1];
                    cur[2 * b] += d[b][0] * a + d[b][1] * c; cur[2 * b + 1] += d[b][2] * a + d[b][3] * c;
                }
                cur[K] += dc * F[K];
                if (hmax (vabs (F[K])) < 1.0e-6 * coreModel.shapeCurrent) { trial = t.moved (F[K]); trialValid = true; } // noyau deja calcule en ce point
                // exp(u + du) = exp(u) exp(du) : du est minuscule, quatre termes donnent la precision complete
                exValid = true; for (int b = 0; b < NB; ++b) { const F64x2 y = F[2 * b] * F64x2 (1.0 / kThermalVoltage); if (maskBits (u[2 * b] > F64x2 (1.0))) { exValid = false; break; } ex[2 * b] = ex[2 * b] * madd (madd (madd (madd (y, 1.0 / 24.0, 1.0 / 6.0), y, 0.5), y, 1.0), y, 1.0); }
                return true;
            }
        }
        return false;
    }

    F64x2 commit (int rate)
    {
        const auto& M = live[rate];
        constexpr int PC = NC + NS;
        F64x4 o[PO]; for (int r = NP / 2; r < PO; ++r) o[r] = F64x4::load (obs + 2 * r);
        for (int p = 0; p < NP; ++p) addColumn<PO - NP / 2> (o + NP / 2, M.twice[PC + p] + 4 * (NP / 2), cur[p]); // obs[0..NP-1] ne sert plus
        for (int r = NP / 2; r < PO; ++r) o[r].store (obs + 2 * r);
        for (int i = 0; i < NC; ++i) { const F64x2 v = obs[NP + i]; ri[i] = v * F64x2 (M.g[i]) - z[i]; rv[i] = v; }
        for (int b = 0; b < NB; ++b) { const F64x2 q = exValid ? ex[2 * b] * F64x2 (bjt[b].transitTime * bjt[b].is) : charge (b, u[2 * b]); iq0[b] = (q - q0[b]) * F64x2 (chargeRate (rate)) - iq0[b] * F64x2 (rate == 0 ? 1.0 : 0.0); q0[b] = q; }
        core.commit (u[K], F64x2 (M.twoOverT), trialValid ? &trial : nullptr);
        for (int i = 0; i < NP; ++i) { uPrev2[i] = uPrev[i]; uPrev[i] = uSave[i]; }
        history = rate == 0 ? std::min (history + 1, 2) : 0; // la parabole demande des pas reguliers
        return obs[NP + NC];
    }
};
} // namespace orion
