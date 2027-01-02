#include "Circuit.h"
#include <algorithm>
#include <cmath>
#include <stdexcept>

namespace orion
{
namespace
{
struct DenseLu
{
    int n; std::vector<double> a; std::vector<int> piv;
    explicit DenseLu (std::vector<double> m, int size) : n (size), a (std::move (m)), piv ((size_t) size)
    {
        for (int k = 0; k < n; ++k)
        {
            int best = k;
            for (int i = k + 1; i < n; ++i) if (std::fabs (at (i, k)) > std::fabs (at (best, k))) best = i;
            piv[(size_t) k] = best;
            if (best != k) for (int j = 0; j < n; ++j) std::swap (at (k, j), at (best, j));
            if (at (k, k) == 0.0) throw std::runtime_error ("ORION : circuit singulier");
            for (int i = k + 1; i < n; ++i)
            {
                const double f = at (i, k) /= at (k, k);
                if (f != 0.0) for (int j = k + 1; j < n; ++j) at (i, j) -= f * at (k, j);
            }
        }
    }
    double& at (int i, int j) { return a[(size_t) (i * n + j)]; }
    double  at (int i, int j) const { return a[(size_t) (i * n + j)]; }
    void solve (std::vector<double>& b) const
    {
        for (int k = 0; k < n; ++k) std::swap (b[(size_t) k], b[(size_t) piv[(size_t) k]]);
        for (int k = 0; k < n; ++k) for (int i = k + 1; i < n; ++i) b[(size_t) i] -= at (i, k) * b[(size_t) k];
        for (int k = n - 1; k >= 0; --k)
        {
            for (int j = k + 1; j < n; ++j) b[(size_t) k] -= at (k, j) * b[(size_t) j];
            b[(size_t) k] /= at (k, k);
        }
    }
};
} // namespace

CircuitMatrices computeMatrices (const Circuit& ckt, double T, bool dc)
{
    const int nn = ckt.nodes, ns = (int) ckt.sources.size(), nx = (int) ckt.transformers.size();
    const int nc = (int) ckt.reactances.size(), np = 2 * (int) ckt.bjts.size() + (int) ckt.cores.size() + (int) ckt.probes.size(), nv = (int) ckt.variables.size();
    const int N = nn + ns + nx + (int) ckt.buffers.size();
    std::vector<double> A ((size_t) (N * N), 0.0);
    const auto add = [&] (int r, int c, double v) { A[(size_t) (r * N + c)] += v; };
    const auto stamp = [&] (int a, int b, double y)
    {
        if (a) add (a - 1, a - 1, y);
        if (b) add (b - 1, b - 1, y);
        if (a && b) { add (a - 1, b - 1, -y); add (b - 1, a - 1, -y); }
    };
    CircuitMatrices out;
    for (const auto& r : ckt.resistors) stamp (r.a, r.b, 1.0 / r.ohms);
    for (const auto& v : ckt.variables) stamp (v.a, v.b, v.nominalSiemens);
    for (const auto& c : ckt.reactances)
    {
        const double g = dc ? (c.inductor ? 1.0e3 : 1.0e-12) : (c.inductor ? T / (2.0 * c.value) : 2.0 * c.value / T);
        out.conductance.push_back (g);
        stamp (c.a, c.b, g);
    }
    for (int i = 0; i < nn; ++i) add (i, i, 1.0e-12);
    int row = nn;
    for (const auto& s : ckt.sources) { add (row, s.node - 1, 1.0); add (s.node - 1, row, 1.0); ++row; }
    for (const auto& x : ckt.transformers)
    {
        const auto st = [&] (int nd, double v) { if (nd) { add (row, nd - 1, v); add (nd - 1, row, v); } };
        st (x.s1, 1.0); st (x.s2, -1.0); st (x.p1, -x.ratio); st (x.p2, x.ratio);
        ++row;
    }
    for (const auto& b : ckt.buffers) { add (row, b.out - 1, 1.0); add (row, b.in - 1, -1.0); add (b.out - 1, row, 1.0); ++row; }
    const DenseLu lu (std::move (A), N);

    const int firstProbe = 2 * (int) ckt.bjts.size() + (int) ckt.cores.size();
    const auto port = [&] (int j, int& a, int& b, bool current)
    {
        if (j >= firstProbe) { const auto& p = ckt.probes[(size_t) (j - firstProbe)]; a = current ? p.ia : p.va; b = current ? p.ib : p.vb; return; }
        const int nb2 = 2 * (int) ckt.bjts.size();
        if (j < nb2) { const auto& q = ckt.bjts[(size_t) (j / 2)]; a = q.b; b = (j & 1) ? q.c : q.e; }
        else { a = ckt.cores[(size_t) (j - nb2)].a; b = ckt.cores[(size_t) (j - nb2)].b; }
    };
    out.rows = np + nc + 1 + nv; out.cols = nc + ns + np + nv;
    out.m.assign ((size_t) (out.rows * out.cols), 0.0);
    std::vector<double> x;
    const auto volt = [&] (int a, int b) { return (a ? x[(size_t) (a - 1)] : 0.0) - (b ? x[(size_t) (b - 1)] : 0.0); };
    const auto inject = [&] (int a, int b, double i) { x.assign ((size_t) N, 0.0); if (a) x[(size_t) (a - 1)] += i; if (b) x[(size_t) (b - 1)] -= i; };
    for (int col = 0; col < out.cols; ++col)
    {
        if (col < nc) inject (ckt.reactances[(size_t) col].a, ckt.reactances[(size_t) col].b, 1.0);
        else if (col < nc + ns) { x.assign ((size_t) N, 0.0); x[(size_t) (nn + col - nc)] = 1.0; }
        else if (col < nc + ns + np) { int a, b; port (col - nc - ns, a, b, true); inject (a, b, -1.0); }
        else { const auto& v = ckt.variables[(size_t) (col - nc - ns - np)]; inject (v.a, v.b, 1.0); }
        lu.solve (x);
        const auto put = [&] (int r, double v) { out.m[(size_t) (r * out.cols + col)] = v; };
        for (int i = 0; i < np; ++i) { int a, b; port (i, a, b, false); put (i, volt (a, b)); }
        for (int i = 0; i < nc; ++i) put (np + i, volt (ckt.reactances[(size_t) i].a, ckt.reactances[(size_t) i].b));
        put (np + nc, volt (ckt.output, 0));
        for (int i = 0; i < nv; ++i) put (np + nc + 1 + i, volt (ckt.variables[(size_t) i].a, ckt.variables[(size_t) i].b));
    }
    return out;
}

DcState solveDc (const Circuit& ckt)
{
    if (! ckt.probes.empty()) throw std::invalid_argument ("ORION : point de repos non calcule pour un circuit a sondes");
    const auto mat = computeMatrices (ckt, 1.0, true);
    const int nb = (int) ckt.bjts.size(), np = 2 * nb + (int) ckt.cores.size(), nc = (int) ckt.reactances.size(), ns = (int) ckt.sources.size();
    std::vector<double> u ((size_t) np, 0.0), cur ((size_t) np, 0.0), F ((size_t) np), J ((size_t) (np * np));
    DcState st;
    const auto ex = [] (double v) { const double x = v / kThermalVoltage; return x > 42.0 ? std::exp (42.0) * (x - 41.0) : std::exp (x); };
    constexpr int ramp = 48;
    for (int s = 1; s <= ramp; ++s)
    {
        st.converged = false;
        for (int it = 0; it < 500; ++it)
        {
            std::vector<double> d ((size_t) (4 * nb));
            for (int b = 0; b < nb; ++b)
            {
                const auto& m = ckt.bjts[(size_t) b].m; const double ve = u[(size_t) (2 * b)], vc = u[(size_t) (2 * b + 1)];
                const double ee = ex (ve), ec = ex (vc), ea = 1.0 - vc / m.earlyV, t = m.is * (ee - ec), ge = m.is * ee / kThermalVoltage, gc = m.is * ec / kThermalVoltage;
                cur[(size_t) (2 * b)] = m.is / m.betaF * (ee - 1.0) + t * ea;
                cur[(size_t) (2 * b + 1)] = m.is / m.betaR * (ec - 1.0) - t * ea;
                d[(size_t) (4 * b)] = ge / m.betaF + ge * ea; d[(size_t) (4 * b + 1)] = -gc * ea - t / m.earlyV;
                d[(size_t) (4 * b + 2)] = -ge * ea; d[(size_t) (4 * b + 3)] = gc / m.betaR + gc * ea + t / m.earlyV;
            }
            for (int k = 2 * nb; k < np; ++k) cur[(size_t) k] = u[(size_t) k];
            for (int i = 0; i < np; ++i)
            {
                double f = i < 2 * nb ? u[(size_t) i] : 0.0; // tension nulle aux bornes d'un noyau au repos
                for (int j = 0; j < ns; ++j) f -= mat.at (i, nc + j) * ckt.sources[(size_t) j].dc * s / ramp;
                const auto K = [&] (int j) { return -mat.at (i, nc + ns + j); };
                for (int j = 0; j < np; ++j) f += K (j) * cur[(size_t) j];
                F[(size_t) i] = -f;
                for (int b = 0; b < nb; ++b)
                {
                    J[(size_t) (i * np + 2 * b)] = K (2 * b) * d[(size_t) (4 * b)] + K (2 * b + 1) * d[(size_t) (4 * b + 2)];
                    J[(size_t) (i * np + 2 * b + 1)] = K (2 * b) * d[(size_t) (4 * b + 1)] + K (2 * b + 1) * d[(size_t) (4 * b + 3)];
                }
                for (int k = 2 * nb; k < np; ++k) J[(size_t) (i * np + k)] = K (k);
                if (i < 2 * nb) J[(size_t) (i * np + i)] += 1.0;
            }
            DenseLu (J, np).solve (F);
            double err = 0.0;
            for (int j = 0; j < np; ++j)
            {
                double dx = F[(size_t) j]; err = std::max (err, std::fabs (dx));
                if (j < 2 * nb)
                {
                    if (u[(size_t) j] + dx > 0.5 && dx > 2.0 * kThermalVoltage) dx = std::min (0.2, u[(size_t) j] > 0.0 ? kThermalVoltage * std::log1p (dx / kThermalVoltage) : 0.5);
                    else if (dx < -5.0) dx = -5.0;
                }
                u[(size_t) j] += dx;
            }
            if (err < 1.0e-11) { st.converged = true; break; }
        }
    }
    const auto obs = [&] (int r)
    {
        double v = 0.0;
        for (int j = 0; j < ns; ++j) v += mat.at (r, nc + j) * ckt.sources[(size_t) j].dc;
        for (int j = 0; j < np; ++j) v += mat.at (r, nc + ns + j) * cur[(size_t) j];
        return v;
    };
    st.ports = u;
    for (int i = 0; i < nc; ++i)
    {
        const double v = obs (np + i); const bool ind = ckt.reactances[(size_t) i].inductor;
        st.reactanceV.push_back (ind ? 0.0 : v);
        st.reactanceI.push_back (ind ? mat.conductance[(size_t) i] * v : 0.0);
    }
    st.output = obs (np + nc);
    return st;
}
} // namespace orion
