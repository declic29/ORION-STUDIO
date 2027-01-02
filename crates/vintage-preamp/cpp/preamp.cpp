// The C interface of ORION Vintage Preamp's engine (dsp/Preamp.h), for Orion-Studio. Licence: AGPL-3.0, as the engine.

#include "Preamp.h"

#include <new>

// The same order as `Settings` in src/ffi.rs.
struct OrionPreampSettings
{
    double input, drive, output, load, mix;
    int astria, otherWiring, transformers, oversampling, noise, inverted, autoLevel;
};

namespace {

orion::Structure structureOf(const OrionPreampSettings& s)
{
    orion::Structure out;
    out.model = s.astria != 0 ? orion::ModelType::astria : orion::ModelType::nova;
    out.alternateWiring = s.otherWiring != 0;
    out.transformers = s.transformers != 0;
    out.oversampling = s.oversampling;
    return out;
}

orion::PreampControls controlsOf(const OrionPreampSettings& s)
{
    orion::PreampControls out;
    out.inputDb = s.input;
    out.driveDb = s.drive;
    out.outputDb = s.output;
    out.loadOhms = s.load;
    out.mix = s.mix;
    out.analogNoise = s.noise != 0;
    out.invertPolarity = s.inverted != 0;
    out.autoLevel = s.autoLevel != 0;
    return out;
}

} // namespace

extern "C" {

orion::Preamp* orion_preamp_new() { return new (std::nothrow) orion::Preamp(); }
void orion_preamp_free(orion::Preamp* p) { delete p; }

int orion_preamp_prepare(orion::Preamp* p, double rate, const OrionPreampSettings* s)
{
    try { p->prepare(rate, structureOf(*s), controlsOf(*s)); return 1; }
    catch (...) { return 0; }
}

void orion_preamp_reset(orion::Preamp* p) { p->reset(); }

// For the audio thread, before it plays.
void orion_preamp_set(orion::Preamp* p, const OrionPreampSettings* s)
{
    p->setControls(controlsOf(*s));
    p->requestStructure(structureOf(*s));
}

// Builds the circuit that was asked for. Not for the audio thread.
void orion_preamp_service(orion::Preamp* p)
{
    try { if (p->needsService()) p->service(); }
    catch (...) {}
}

int orion_preamp_latency(const orion::Preamp* p) { return p->latency(); }
double orion_preamp_auto_level(const orion::Preamp* p) { return p->autoLevelDb(); }

void orion_preamp_process(orion::Preamp* p, float* left, float* right, int frames)
{
    float* io[2] = { left, right };
    p->process(io, right != nullptr ? 2 : 1, frames);
}

} // extern "C"
