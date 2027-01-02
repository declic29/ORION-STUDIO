// ORION Vintage Preamp - description d'un circuit et calcul hors temps reel de ses matrices.
// Analyse nodale modifiee, regle des trapezes, reduction aux inconnues non lineaires.
#pragma once
#include <vector>

namespace orion
{
constexpr double kThermalVoltage = 0.02585; // V, vers 27 degres C

struct BjtModel { double is, betaF, betaR, earlyV, transitTime, cbCap; };

/** Noyau en grandeurs effectives : flux (V.s) et courant (A) ramenes au primaire. */
struct CoreModel { double fluxSat, shapeCurrent, pinCurrent, reversible, airInductance, gapInductance; };

struct Circuit
{
    struct Resistor { int a, b; double ohms; };
    struct Reactance { int a, b; double value; bool inductor; };
    struct Source { int node; double dc; };
    struct Ideal { int p1, p2, s1, s2; double ratio; };
    struct Bjt { int c, b, e; BjtModel m; };
    struct Core { int a, b; CoreModel m; };
    struct Variable { int a, b; double nominalSiemens; };
    struct Buffer { int in, out; };                         // suiveur ideal : V(out) = V(in), courant d'entree nul
    struct Probe { int va, vb, ia, ib; };                   // tension observee va-vb, courant allant de ia vers ib

    std::vector<Resistor> resistors; std::vector<Reactance> reactances; std::vector<Source> sources;
    std::vector<Ideal> transformers; std::vector<Bjt> bjts; std::vector<Core> cores; std::vector<Variable> variables;
    std::vector<Buffer> buffers; std::vector<Probe> probes;
    int nodes = 0, output = 0;

    int  node() { return ++nodes; }
    void r (int a, int b, double ohms) { resistors.push_back ({ a, b, ohms }); }
    void c (int a, int b, double f) { reactances.push_back ({ a, b, f, false }); }
    void l (int a, int b, double h) { reactances.push_back ({ a, b, h, true }); }
    int  source (double dc) { const int n = node(); sources.push_back ({ n, dc }); return n; }
    void ideal (int p1, int p2, int s1, int s2, double n) { transformers.push_back ({ p1, p2, s1, s2, n }); }
    void bjt (int col, int base, int em, const BjtModel& m) { bjts.push_back ({ col, base, em, m }); if (m.cbCap > 0) c (base, col, m.cbCap); }
    void core (int a, int b, const CoreModel& m) { cores.push_back ({ a, b, m }); }
    void buffer (int in, int out) { buffers.push_back ({ in, out }); }
    void probe (int va, int vb, int ia, int ib) { probes.push_back ({ va, vb, ia, ib }); }
    void variable (int a, int b, double g) { variables.push_back ({ a, b, g }); }
};

/** Matrice observations x excitations.
    Observations : tensions des jonctions et noyaux, tensions des reactances, sortie, tensions des elements variables.
    Excitations  : memoires des reactances, sources, courants des jonctions et noyaux, courants des elements variables. */
struct CircuitMatrices
{
    int rows = 0, cols = 0;
    std::vector<double> m;            // rows x cols
    std::vector<double> conductance;  // conductance equivalente de chaque reactance
    double at (int r, int c) const { return m[(size_t) (r * cols + c)]; }
};

struct DcState { std::vector<double> ports, reactanceV, reactanceI; double output = 0; bool converged = false; };

/** Calcul des matrices pour un pas de temps donne (secondes). steadyState : condensateurs ouverts, inductances en court-circuit. */
CircuitMatrices computeMatrices (const Circuit&, double timeStep, bool steadyState = false);

/** Point de repos d'un circuit sans sonde. Alloue de la memoire : jamais dans le thread audio. */
DcState solveDc (const Circuit&);
} // namespace orion
