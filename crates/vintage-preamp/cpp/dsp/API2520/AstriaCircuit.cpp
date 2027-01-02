#include "AstriaCircuit.h"
#include <cmath>

namespace orion::astria
{
namespace
{
constexpr double kPrimaryOhms = 6.8, kSecondaryOhms = 6.7; // B, confiance faible : P117, P118
double dcr (const Config& c, double x) { return c.transformers ? x : 1.0e-3; }
CoreModel idealCore() { return { 1.0e9, 1.0e9 / (3.0 * 1.0e4), 1.0, 1.0, 0.0, 0.0 }; } // inductance lineaire de 10000 H
} // namespace

Circuit makeInput (const Config& cfg)
{
    Circuit k;
    const bool series = cfg.inputImpedance == InputImpedance::ohms600;
    const int in = k.source (0.0), a = k.node(), t = k.node(), s = k.node(), z = k.node();
    k.r (in, a, cfg.sourceOhms + dcr (cfg, series ? 86.0 : 21.5)); // P218 (remplacant)
    CoreModel m = cfg.transformers ? cfg.calibration.ap2622 : idealCore();
    if (cfg.transformers && ! series) { m.fluxSat *= 0.5; m.shapeCurrent *= 2.0; m.pinCurrent *= 2.0; m.airInductance *= 0.25; } // primaires en parallele
    k.core (a, 0, m);
    k.ideal (a, 0, t, 0, series ? 4.0 : 8.0);                         // P098
    k.r (t, s, dcr (cfg, 1190.0));                                    // P218 (remplacant)
    k.r (s, z, 5100.0); k.c (z, 0, 220e-12);                          // R4, C5
    k.r (s, 0, 10e6);                                                 // P087
    // C6 et C7 (1000 pF vers la masse) : sans effet sous 1 MHz avec ces sources, non modelises.
    k.output = s;
    return k;
}

Circuit makeAmp()
{
    Circuit k;
    const int s = k.source (0.0), m = k.node(), x = k.node(), g = k.node(), o = k.node();
    k.variable (m, x, kGainNominal); k.c (x, 0, 250e-6);              // R2 et ajustement, C3
    k.r (m, o, kFeedbackOhms); k.c (m, o, 120e-12);                   // R3, C4
    k.c (g, 0, kInternalCap); k.r (g, 0, kOpenLoopGain / k2520.transconductance);
    k.buffer (g, o);
    k.probe (s, m, 0, g);                                             // etage de gain
    k.probe (g, 0, g, 0);                                             // limite de tension et charge de l'etage de sortie
    k.output = o;
    return k;
}

Circuit makeOutput (const Config& cfg)
{
    Circuit k;
    const double n = (double) (int) cfg.outputRatio;
    const int o = k.source (0.0), q = k.node(), t = k.node(), out = k.node();
    k.r (o, q, dcr (cfg, kPrimaryOhms));                              // liaison directe (P216)
    k.core (q, 0, cfg.transformers ? cfg.calibration.ap2503 : idealCore());
    k.ideal (q, 0, t, 0, n);                                          // P107
    k.r (t, out, dcr (cfg, kSecondaryOhms * n));
    k.variable (out, 0, kLoadNominal);
    k.output = out;
    return k;
}

double outputDc (const Config& cfg) { return cfg.transformers ? kOffsetVolts / kPrimaryOhms : 0.0; }

double minimumLoad (OutputRatio r) { return r == OutputRatio::one ? 75.0 : r == OutputRatio::two ? 300.0 : 600.0; }

double gainConductance (const Config& cfg, double totalDb)
{
    const double n = (double) (int) cfg.outputRatio, step = cfg.inputImpedance == InputImpedance::ohms600 ? 4.0 : 8.0;
    const double load = 600.0 / (n * n), divider = load / (load + dcr (cfg, kPrimaryOhms) + dcr (cfg, kSecondaryOhms) / n); // au milieu de bande
    const double a = std::pow (10.0, totalDb / 20.0) / (step * n * divider);
    return a > 1.0 ? std::fmin ((a - 1.0) / kFeedbackOhms, 1.0 / kMinimumGainOhms) : 0.0;
}
} // namespace orion::astria
