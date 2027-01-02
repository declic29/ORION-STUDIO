#include "Preamp.h"
#include <algorithm>
#include <cmath>

namespace orion
{
namespace { double lin (double d) { return std::pow (10.0, d / 20.0); } }

struct Preamp::Voice
{
    Structure s; std::unique_ptr<nova::Engine> nova; std::unique_ptr<astria::Engine> astria; std::vector<double> pad[2]; size_t pos = 0; double noiseGain = 0;
    void set (const PreampControls& c) { if (nova) nova->setControls ({ c.inputDb, c.driveDb, c.outputDb, c.loadOhms }); else astria->setControls ({ c.inputDb, c.driveDb, c.outputDb, c.loadOhms }); }
    /** Repart du repos, directement aux reglages demandes : sans cela les commandes glisseraient depuis leurs valeurs par defaut. */
    void reset (const PreampControls& c) { set (c); if (nova) nova->reset(); else astria->reset(); for (auto& p : pad) std::fill (p.begin(), p.end(), 0.0); pos = 0; }
};

Preamp::Preamp() = default;
Preamp::~Preamp() { delete pending.exchange (nullptr); delete retired.exchange (nullptr); }

std::unique_ptr<Preamp::Voice> Preamp::build (const Structure& s) const
{
    auto v = std::make_unique<Voice>(); v->s = s; int lat = 0; double floorDbfs;
    if (s.model == ModelType::nova)
    {
        nova::Config c; c.inputImpedance = s.alternateWiring ? nova::InputImpedance::ohms300 : nova::InputImpedance::ohms1200; c.transformers = s.transformers;
        v->nova = std::make_unique<nova::Engine>(); v->nova->prepare (rate, s.oversampling, c); lat = v->nova->latency();
        floorDbfs = -85.0 - nova::Engine::kReferenceDbu - (38.0 - 36.61); // P063 : -85 dBm en sortie pour 38 dB de gain
    }
    else
    {
        astria::Config c; c.inputImpedance = s.alternateWiring ? astria::InputImpedance::ohms600 : astria::InputImpedance::ohms150; c.transformers = s.transformers;
        v->astria = std::make_unique<astria::Engine>(); v->astria->prepare (rate, s.oversampling, c); lat = v->astria->latency();
        floorDbfs = -129.0 + astria::kBaseGainDb - astria::Engine::kReferenceDbu; // fiche 312 : -129 dBm ramenes a l'entree
    }
    for (auto& p : v->pad) p.assign ((size_t) std::max (0, fixedLatency - lat), 0.0);
    v->noiseGain = lin (floorDbfs) / std::sqrt (2.0) * std::sqrt (std::max (1.0, rate / 40000.0)); // densite donnee de 20 Hz a 20 kHz
    return v;
}

void Preamp::prepare (double sampleRate, const Structure& s, const PreampControls& c)
{
    rate = sampleRate; controls = c; fixedLatency = 0;
    for (int f : { 1, 2, 4, 8 }) { int q = f; while (rate * q < 176000.0 && q < 8) q *= 2; Oversampler o; o.prepare (rate, q); fixedLatency = std::max (fixedLatency, o.latency()); }
    delete pending.exchange (nullptr); delete retired.exchange (nullptr); next.reset();
    wanted.store (s.pack()); built = s.pack(); current = build (s);
    for (auto& d : dry) d.assign ((size_t) fixedLatency + 1, 0.0);
    makeup.assign ((size_t) fixedLatency + 1, 0.0); follow = 1.0 - std::exp (-1.0 / (0.020 * rate)); // 20 ms, comme les commandes des moteurs
    prerollLength = (int) (0.030 * rate) + fixedLatency; fadeLength = std::max (1, (int) (0.030 * rate)); ramp = 1.0 - std::exp (-1.0 / (0.005 * rate)); slow = 1.0 - std::exp (-1.0 / (0.4 * rate)); glide = 1.0 - std::exp (-1.0 / (0.25 * rate));
    reset();
}

void Preamp::reset()
{
    if (current) current->reset (controls);
    if (next) { Voice* none = nullptr; if (retired.compare_exchange_strong (none, next.get())) next.release(); else next->reset (controls); }
    for (auto& d : dry) std::fill (d.begin(), d.end(), 0.0);
    makeupPos = 0; fillMakeup = true; staticDb = 1.0e9;
    dryPos = 0; preroll = 0; fadePos = 0; wake = 0; engineAsleep = false;
    sMix = controls.mix; sPolarity = controls.invertPolarity ? -1 : 1; sBypass = controls.bypass ? 1 : 0; sStatic = controls.autoLevel ? lin (-controls.inputDb - controls.outputDb) : 1; trim = trimTarget = 1; powerDry = powerWet = 0; meter = 0;
}

void Preamp::service()
{
    delete retired.exchange (nullptr, std::memory_order_acq_rel);
    const auto w = wanted.load (std::memory_order_acquire); if (w == built) return;
    auto v = build (Structure::unpack (w)); built = w;
    delete pending.exchange (v.release(), std::memory_order_acq_rel); // une demande plus recente remplace la precedente
}

double Preamp::noise() { double s = 0; for (int i = 0; i < 4; ++i) { seed ^= seed << 13; seed ^= seed >> 7; seed ^= seed << 17; s += (double) (seed >> 11) * (1.0 / 9007199254740992.0); } return (s - 2.0) * 1.7320508; } // variance unite

void Preamp::runVoice (Voice& v, const double (*in)[kChunk], double (*out)[kChunk], int n)
{
    const double g = controls.analogNoise ? v.noiseGain / lin (controls.inputDb) : 0.0;
    for (int c = 0; c < 2; ++c) for (int i = 0; i < n; ++i) out[c][i] = in[c][i] + (g > 0 ? g * noise() : 0.0);
    double* p[2] = { out[0], out[1] }; const double* q[2] = { out[0], out[1] };
    v.set (controls); if (v.nova) v.nova->process (q, p, 2, n); else v.astria->process (q, p, 2, n);
    if (const size_t m = v.pad[0].size()) for (int i = 0; i < n; ++i) { for (int c = 0; c < 2; ++c) std::swap (v.pad[c][v.pos], out[c][i]); v.pos = (v.pos + 1) % m; }
}

template <class Sample>
void Preamp::process (Sample* const* io, int channels, int samples)
{
    const ScopedNoDenormals noDenormals;
    if (! current || channels < 1) return;
    const bool stereo = channels > 1;
    for (int start = 0; start < samples; start += kChunk)
    {
        const int n = std::min (kChunk, samples - start); double in[2][kChunk], late[2][kChunk], wet[2][kChunk], other[2][kChunk];
        for (int i = 0; i < n; ++i)
        {
            for (int c = 0; c < 2; ++c) { const double x = (double) io[stereo ? c : 0][start + i]; in[c][i] = std::fabs (x) < 1.0e4 ? x : 0.0; dry[c][dryPos] = in[c][i]; }
            dryPos = (dryPos + 1) % dry[0].size(); for (int c = 0; c < 2; ++c) late[c][i] = dry[c][dryPos];
        }
        // bypass complet : le moteur s'arrete ; au retour il est remis a zero et relance avant le fondu
        const bool idle = controls.bypass && sBypass > 0.99999;
        if (idle) { engineAsleep = true; sBypass = 1; }
        else if (engineAsleep) { engineAsleep = false; current->reset (controls); wake = prerollLength; }
        // le nouveau moteur n'est pris que si la place pour liberer l'ancien est libre
        if (! next && retired.load (std::memory_order_acquire) == nullptr) if (Voice* p = pending.exchange (nullptr, std::memory_order_acq_rel)) { next.reset (p); next->reset (controls); preroll = prerollLength; fadePos = 0; }
        const double target = controls.bypass || wake > 0 ? 1.0 : 0.0;
        if (idle)
        {
            if (next) { retired.store (current.release(), std::memory_order_release); current = std::move (next); } // echange sans fondu : rien n'est audible
            for (int c = 0; c < (stereo ? 2 : 1); ++c) for (int i = 0; i < n; ++i) io[c][start + i] = (Sample) late[c][i];
            sMix = controls.mix; sPolarity = controls.invertPolarity ? -1 : 1; fillMakeup = true; continue;
        }
        runVoice (*current, in, wet, n); wake = std::max (0, wake - n);
        if (next)
        {
            runVoice (*next, in, other, n);
            if (preroll > 0) preroll -= n;
            else
            {
                for (int i = 0; i < n; ++i) { const double u = std::min (1.0, (double) (fadePos + i) / fadeLength), w = 0.5 - 0.5 * std::cos (3.141592653589793 * u); for (int c = 0; c < 2; ++c) wet[c][i] += w * (other[c][i] - wet[c][i]); }
                fadePos += n; if (fadePos >= fadeLength) { retired.store (current.release(), std::memory_order_release); current = std::move (next); }
            }
        }
        // compensation : gains connus tout de suite, puis ajustement lent sur la puissance mesuree
        // Elle suit la meme courbe que les commandes du moteur (20 ms, en dB), au meme instant : sinon un saut d'OUTPUT ferait un pic enorme.
        const double known = controls.autoLevel ? -controls.inputDb - controls.outputDb : 0.0; if (fillMakeup) { fillMakeup = false; makeupDb = known; std::fill (makeup.begin(), makeup.end(), known); }
        const double pol = controls.invertPolarity ? -1.0 : 1.0;
        for (int i = 0; i < n; ++i)
        {
            sMix += ramp * (controls.mix - sMix); sPolarity += ramp * (pol - sPolarity); sBypass += ramp * (target - sBypass); if (std::fabs (sBypass - target) < 1e-6) sBypass = target;
            makeupDb += follow * (known - makeupDb); makeup[makeupPos] = makeupDb; makeupPos = (makeupPos + 1) % makeup.size(); if (std::fabs (makeup[makeupPos] - staticDb) > 1.0e-4) { staticDb = makeup[makeupPos]; sStatic = lin (staticDb); } wet[0][i] *= sStatic; wet[1][i] *= sStatic;
            powerDry += slow * (0.5 * (late[0][i] * late[0][i] + late[1][i] * late[1][i]) - powerDry); powerWet += slow * (0.5 * (wet[0][i] * wet[0][i] + wet[1][i] * wet[1][i]) - powerWet);
            if (++meter >= 64) { meter = 0; if (! controls.autoLevel) trimTarget = 1; else if (powerDry > 1.0e-7 && powerWet > 1.0e-10) trimTarget = std::min (4.0, std::max (0.25, std::sqrt (powerDry / powerWet))); } // +/- 12 dB ; fige sous -70 dBFS
            trim += glide * (trimTarget - trim); const double g = trim;
            for (int c = 0; c < (stereo ? 2 : 1); ++c) { const double y = (late[c][i] + sMix * (wet[c][i] * g - late[c][i])) * sPolarity; io[c][start + i] = (Sample) (y + sBypass * (late[c][i] - y)); }
        }
    }
    shownAuto.store (20 * std::log10 (std::max (1e-9, sStatic * trim)), std::memory_order_relaxed);
}
template void Preamp::process<float> (float* const*, int, int);
template void Preamp::process<double> (double* const*, int, int);
} // namespace orion
