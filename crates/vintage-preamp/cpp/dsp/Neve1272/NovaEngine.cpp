#include "NovaEngine.h"
#include <algorithm>
#include <cmath>

namespace orion::nova
{
namespace
{
constexpr int kTickSamples = 32;          // pas de mise a jour des commandes, au rythme interne
constexpr double kNominalGainDb = 36.61;  // gain du circuit par defaut (source 200 ohms, charge 600 ohms), verifie par les tests
constexpr double kParallelGainDb = 3.227; // en plus avec les primaires en parallele (300 ohms), meme source
constexpr double kPeakVoltsAt0dBu = 0.7745966692414834 * 1.4142135623730951;
double db (double x) { return std::pow (10.0, x / 20.0); }
double sane (double x) { return std::fabs (x) < 1.0e4 ? x : 0.0; } // ecarte NaN et infinis
double clampTo (double x, double lo, double hi) { return x < lo ? lo : x > hi ? hi : x; }
} // namespace

void Engine::prepare (double sampleRate, int oversampling, const Config& cfg)
{
    int factor = oversampling >= 8 ? 8 : oversampling >= 4 ? 4 : oversampling >= 2 ? 2 : 1;
    while (sampleRate * factor < 176000.0 && factor < 8) factor *= 2;
    os.prepare (sampleRate, factor);
    nominalGain = kNominalGainDb + (cfg.inputImpedance == InputImpedance::ohms300 ? kParallelGainDb : 0.0);
    const double rate = sampleRate * factor;
    n1.prepare (makeBlock1 (cfg), rate, cfg.saturationSubsteps, cfg.iterationBudget);
    const auto second = makeBlock2 (cfg, findTrimmer (cfg));
    n2.prepare (second, rate, cfg.saturationSubsteps, cfg.iterationBudget);
    repos = outputStageCurrent (second, n2.restState());
    smooth = 1.0 - std::exp (-kTickSamples / (0.020 * rate)); // constante de temps de 20 ms
    sleepAfter = (int) sampleRate;
    clearStats();
    reset();
}

void Engine::reset()
{
    n1.reset(); n2.reset(); os.reset();
    tick = 0; quiet = 0; sleeping = false;
    applyControls (true);
}

void Engine::setControls (const Controls& c)
{
    tInput.store (clampTo (c.inputDb, -24.0, 24.0), std::memory_order_relaxed);
    tDrive.store (clampTo (c.driveDb, 0.0, 30.0), std::memory_order_relaxed);
    tOutput.store (clampTo (c.outputDb, -60.0, 0.0), std::memory_order_relaxed);
    tLoad.store (clampTo (c.loadOhms, 150.0, 10000.0), std::memory_order_relaxed);
}

void Engine::applyControls (bool force)
{
    const double ti = tInput.load (std::memory_order_relaxed), td = tDrive.load (std::memory_order_relaxed),
                 to = tOutput.load (std::memory_order_relaxed), tl = std::log (tLoad.load (std::memory_order_relaxed));
    const auto move = [&] (double& s, double t) { if (s == t && ! force) return false; s = force || std::fabs (t - s) < 1.0e-5 ? t : s + smooth * (t - s); return true; };
    const bool a = move (sInput, ti), b = move (sDrive, td), c = move (sOutput, to), d = move (sLoad, tl);
    if (a) inGain = kPeakVoltsAt0dBu * db (kReferenceDbu - nominalGain + sInput);
    if (b)
    {
        const double g = driveConductance (sDrive); n1.setVariables (&g);
        outGain = db (-sDrive) / (kPeakVoltsAt0dBu * db (kReferenceDbu));
    }
    if (c || d)
    {
        pot = db (sOutput);
        const double v[2] = { 1.0 / (1.0 + kPotOhms * pot * (1.0 - pot)), std::exp (-sLoad) };
        n2.setVariables (v);
    }
}

F64x2 Engine::frame (F64x2 x)
{
    return os.process (x, [this] (F64x2 v)
    {
        if (++tick >= kTickSamples) { tick = 0; applyControls (false); }
        const F64x2 y = n2.process (n1.process (v * F64x2 (inGain)) * F64x2 (pot));
        return y * F64x2 (outGain);
    });
}

template <class Sample>
void Engine::process (const Sample* const* in, Sample* const* out, int channels, int samples)
{
    const ScopedNoDenormals noDenormals;
    const bool stereo = channels > 1;
    for (int i = 0; i < samples; ++i)
    {
        const double l = sane ((double) in[0][i]), r = stereo ? sane ((double) in[1][i]) : l;
        const bool silent = std::fabs (l) < 1.0e-9 && std::fabs (r) < 1.0e-9;
        if (sleeping) { if (silent) { out[0][i] = Sample (0); if (stereo) out[1][i] = Sample (0); continue; } sleeping = false; quiet = 0; }
        F64x2 y = frame (F64x2 (l, r));
        const double m = hmax (vabs (y));
        if (! (m < 1.0e3)) { ++guards; n1.reset(); n2.reset(); os.reset(); applyControls (true); y = F64x2 (0.0); } // dernier recours
        quiet = silent && m < 3.0e-8 ? quiet + 1 : 0; // -150 dBFS
        if (quiet > sleepAfter) sleeping = true;
        out[0][i] = (Sample) y.get (0); if (stereo) out[1][i] = (Sample) y.get (1);
    }
}

template void Engine::process<float> (const float* const*, float* const*, int, int);
template void Engine::process<double> (const double* const*, double* const*, int, int);
} // namespace orion::nova
