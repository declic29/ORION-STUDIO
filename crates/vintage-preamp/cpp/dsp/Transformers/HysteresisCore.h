// ORION Vintage Preamp - noyau magnetique de Jiles-Atherton, integration exponentielle.
// Le flux total vaut (1-c)*Mi + c*Man(i) + Lair*i. Mi poursuit Man avec la longueur k.
// L'entrefer est une inductance lineaire vue par le meme flux.
#pragma once
#include "../Common/Circuit.h"
#include "../Common/Simd.h"

namespace orion
{
class HysteresisCore
{
public:
    void prepare (const CoreModel& model, double totalDcCurrent)
    {
        m = model;
        double i = totalDcCurrent;
        if (m.gapInductance > 0.0) // repartition du courant continu entre fer et entrefer
        {
            double lo = -std::fabs (i) - 1e-12, hi = -lo;
            for (int n = 0; n < 200; ++n) { const double x = 0.5 * (lo + hi); (x + staticFlux (x) / m.gapInductance > i ? hi : lo) = x; }
            i = 0.5 * (lo + hi);
        }
        current = F64x2 (i); F64x2 d;
        anhyst = anhysteretic (current, d); irreversible = anhyst;
        flux = total (current, irreversible, anhyst); voltage = F64x2 (0.0);
    }

    struct Trial
    {
        F64x2 flux, slope, irr, anh, irrSlope, anhSlope;
        /** Meme point, deplace d'un courant infime : l'erreur est du second ordre. */
        Trial moved (F64x2 d) const { Trial t = *this; t.flux += slope * d; t.irr += irrSlope * d; t.anh += anhSlope * d; return t; }
    };

    /** Essai pour un courant donne, sans modifier l'etat. */
    Trial evaluate (F64x2 i) const
    {
        Trial t; F64x2 s1;
        const F64x2 di = i - current, x = vabs (di) + F64x2 (1e-30), dir = select (di < F64x2 (0.0), F64x2 (-1.0), F64x2 (1.0));
        t.anh = anhysteretic (i, s1);
        const F64x2 sl = (t.anh - anhyst) / x, y0 = anhyst - irreversible, y1 = t.anh - irreversible, zero (0.0);
        const F64x2 cross = (y0 * dir) < zero, frozen = cross & ((y1 * dir) <= zero);
        const F64x2 safe = sl + select (sl < zero, F64x2 (-1e-300), F64x2 (1e-300));
        const F64x2 xe = select (cross, y1 / safe, x), yy = select (cross, zero, y0);
        const F64x2 k (m.pinCurrent), e = vexp (-(xe / k)), ome = F64x2 (1.0) - e;
        t.irr = select (frozen, irreversible, t.anh - (sl * k * ome + yy * e));
        const F64x2 sd = s1 * dir, ds = (sd - sl) / x;
        F64x2 dm = (sd - (ds * k * ome + sl * e - yy * e / k)) * dir;
        dm = select (cross, s1 * ome, dm);
        dm = select (frozen, zero, vmax (dm, zero));
        t.flux = total (i, t.irr, t.anh);
        t.irrSlope = dm; t.anhSlope = s1;
        t.slope = dm * F64x2 (1.0 - m.reversible) + s1 * F64x2 (m.reversible) + F64x2 (m.airInductance);
        return t;
    }

    void commit (F64x2 i, F64x2 twoOverT, const Trial* known = nullptr)
    {
        const Trial t = known != nullptr ? *known : evaluate (i);
        voltage = twoOverT * (t.flux - flux) - voltage;
        flux = t.flux; irreversible = t.irr; anhyst = t.anh; current = i;
    }

    CoreModel m {};
    F64x2 current, irreversible, anhyst, flux, voltage;

private:
    double staticFlux (double i) const { F64x2 d; const F64x2 a = anhysteretic (F64x2 (i), d); return a.get (0) + m.airInductance * i; }
    F64x2 total (F64x2 i, F64x2 irr, F64x2 anh) const { return irr * F64x2 (1.0 - m.reversible) + anh * F64x2 (m.reversible) + i * F64x2 (m.airInductance); }

    /** Fonction de Langevin et sa derivee. */
    F64x2 anhysteretic (F64x2 i, F64x2& slope) const
    {
        const F64x2 one (1.0), x = i / F64x2 (m.shapeCurrent), x2 = x * x, a = vabs (x);
        const F64x2 e = vexp (a * F64x2 (-2.0)), coth = (one + e) / (one - e + F64x2 (1e-300)), inv = one / (a + F64x2 (1e-300));
        F64x2 l = coth - inv; l = select (x < F64x2 (0.0), -l, l);
        const F64x2 dl = one - coth * coth + inv * inv;
        const F64x2 ls = x * (F64x2 (1.0 / 3.0) - x2 * (F64x2 (1.0 / 45.0) - x2 * (F64x2 (2.0 / 945.0) - x2 * F64x2 (1.0 / 4725.0))));
        const F64x2 ds = F64x2 (1.0 / 3.0) - x2 * (F64x2 (1.0 / 15.0) - x2 * (F64x2 (2.0 / 189.0) - x2 * F64x2 (1.0 / 675.0)));
        const F64x2 small = a < F64x2 (0.2);
        slope = select (small, ds, dl) * F64x2 (m.fluxSat / m.shapeCurrent);
        return select (small, ls, l) * F64x2 (m.fluxSat);
    }
};
} // namespace orion
