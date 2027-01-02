#include "NovaCircuit.h"
#include <cmath>

namespace orion::nova
{
Circuit makeBlock1 (const Config& cfg)
{
    Circuit k;
    const int in = k.source (0.0), v24 = k.source (24.0);
    // 10468. Primaires en parallele : moitie moins de spires, courant double.
    const bool par = cfg.inputImpedance == InputImpedance::ohms300;
    const double q = par ? 0.25 : 1.0;
    CoreModel cm = cfg.transformers ? cfg.core10468 : linearCore (1000.0);
    if (par) { cm.fluxSat *= 0.5; cm.shapeCurrent *= 2.0; cm.pinCurrent *= 2.0; cm.airInductance *= 0.25; }
    const int a0 = k.node(), a = k.node(), s0 = k.node(), s = k.node();
    k.r (in, a0, cfg.sourceOhms + 47.7 * q);  // P072, P073 : 23,7 + 24,0 ohms
    k.l (a0, a, 2.57e-3 * q);                 // P076, mesure partielle
    k.core (a, 0, cm);
    k.ideal (a, 0, s0, 0, par ? 3.962 : 1.981); // C, rapport des inductances P070 et P071
    k.r (s0, s, 275.5);                       // P074, P075
    k.c (s, 0, 180e-12); k.r (s, 0, 5600.0);  // C2, R1 du 1272
    // Etage 1, BA283 N-V
    const int b4 = k.node(), c4 = k.node(), e4 = k.node(), y = k.node(), d = k.node(), n = k.node(), c5 = k.node(), e5 = k.node(),
              sOut = k.node(), e6 = k.node(), p = k.node(), t = k.node();
    k.r (s, 0, 120e3);                        // R9
    k.c (s, b4, 10e-6);                       // C8
    k.r (b4, y, 68e3); k.r (y, 0, 1500.0); k.c (y, 0, 125e-6); k.r (e5, y, 470.0); // R10, R15, C13, R14
    k.bjt (c4, b4, e4, kBC184C);              // T4
    k.c (b4, c4, 100e-12); k.c (b4, e4, 1500e-12); k.c (c4, 0, 680e-12); // C9, C10, C11
    k.r (c4, d, 47e3); k.r (d, n, 33e3); k.c (d, 0, 22e-6); // R12, R11, C12
    k.bjt (c5, c4, e5, kBC184C);              // T5
    k.c (e5, sOut, 22e-6); k.r (sOut, 0, 10e3); // C14, R16
    k.r (n, c5, 5100.0);                      // R13
    k.bjt (n, c5, e6, kBC184C);               // T6
    k.r (e6, e4, kStage1Feedback); k.r (e4, 0, 390.0); // R17, R18
    k.c (e6, 0, 1000e-12); k.c (e6, p, 22e-6); k.r (p, 0, 51e3); // C16, C15, R20
    k.c (e4, t, 400e-6); k.r (t, 0, 1800.0);  // C17, R19
    k.r (n, v24, 270.0); k.c (n, 0, 1000e-6); // R2, C1 du 1272
    k.r (p, 0, kPotOhms);                     // potentiometre, charge constante
    k.variable (t, 0, 1.0e-9);
    k.output = p;
    return k;
}

Circuit makeBlock2 (const Config& cfg, double rv)
{
    Circuit k;
    const int in = k.source (0.0), v24 = k.source (24.0);
    const int l = k.node(), l1 = k.node(), b1 = k.node(), c1 = k.node(), e1 = k.node(), w = k.node(), e3 = k.node(), e2 = k.node(),
              b = k.node(), f = k.node(), fo = k.node(), m = k.node(), q = k.node(), s0 = k.node(), o = k.node(), zb = k.node();
    k.variable (in, l, kRthNominal);
    k.c (l, l1, 10e-6); k.r (l1, b1, 2200.0);                              // C1, R1
    k.bjt (c1, b1, e1, kBC184C);                                           // T1
    k.c (b1, c1, 220e-12); k.c (b1, e1, 4700e-12);                         // C2, C3
    k.r (b1, w, 56e3); k.r (e3, w, 4700.0 * (1.0 - rv) + 1.0); k.r (w, 0, 4700.0 * rv + 1.0); // R2, RV1
    k.r (m, c1, 68e3); k.r (e1, 0, 1200.0);                                // R3, R4
    k.r (f, e1, 3300.0); k.c (f, e1, 330e-12); k.c (b, f, 80e-6);          // R5, C5, C4
    k.bjt (b, c1, e2, kBC184C); k.r (e2, 0, 18e3);                         // T2, R6
    k.bjt (b, e2, e3, k2N3055); k.r (e3, 0, 47.0);                         // T3, R7
    k.c (m, e3, 80e-6); k.c (b, fo, 80e-6); k.r (fo, 0, 33e3);             // C6, C7, R8
    k.r (m, v24, 12.0); k.c (m, 0, 1250e-6);                               // R5 et C3 du 1272
    k.r (b, q, 14.5); k.core (q, m, cfg.transformers ? cfg.coreLO1166 : linearCore (50.0)); // LO1166, P167
    k.ideal (q, m, s0, 0, 1.68); k.r (s0, o, 22.0);                        // P171, P168
    k.variable (o, 0, kLoadNominal);
    k.r (o, zb, 1500.0); k.c (zb, 0, 0.01e-6);                             // R4, C4 du 1272
    k.output = o;
    return k;
}

double outputStageCurrent (const Circuit&, const DcState& st)
{
    const double vbe = st.ports[4], vbc = st.ports[5], x = k2N3055.is * (std::exp (vbe / kThermalVoltage) - std::exp (vbc / kThermalVoltage));
    return x * (1.0 - vbc / k2N3055.earlyV);
}

double findTrimmer (const Config& cfg)
{
    double lo = 0.02, hi = 0.98; // le courant diminue quand rv augmente
    for (int i = 0; i < 40; ++i)
    {
        const double rv = 0.5 * (lo + hi); const auto k = makeBlock2 (cfg, rv); const auto st = solveDc (k);
        (outputStageCurrent (k, st) > cfg.quiescentCurrent ? lo : hi) = rv;
    }
    return 0.5 * (lo + hi);
}

double driveConductance (double db)
{
    const double g = (1.0 + kStage1Feedback / kStage1Shunt) * std::pow (10.0, db / 20.0);
    const double s = (g - 1.0) / kStage1Feedback - 1.0 / kStage1Shunt;
    return s > 0.0 ? s : 0.0;
}
} // namespace orion::nova
