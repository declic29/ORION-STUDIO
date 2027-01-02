// ORION Vintage Preamp - chaine complete : NOVA ou ASTRIA, mix, polarite, bypass, compensation de niveau.
// Independant de JUCE : c'est cette classe qu'un DAW comme ORION peut integrer directement.
#pragma once
#include "API2520/AstriaEngine.h"
#include "Neve1272/NovaEngine.h"
#include <atomic>
#include <cstdint>
#include <memory>
#include <vector>

namespace orion
{
enum class ModelType { nova = 0, astria = 1 };

/** Reglages qui changent le circuit : un nouveau moteur est prepare hors du thread audio, puis raccorde en fondu. */
struct Structure
{
    ModelType model = ModelType::nova;
    bool alternateWiring = false; // primaires du transformateur d'entree : NOVA 1200 (standard) ou 300 ohms ; ASTRIA 150 (standard) ou 600 ohms
    bool transformers = true;
    int  oversampling = 4;      // 1, 2, 4 ou 8, releve au besoin pour calculer a 176,4 kHz au moins
    std::uint32_t pack() const { return (std::uint32_t) model | (alternateWiring ? 2u : 0u) | (transformers ? 4u : 0u) | ((std::uint32_t) oversampling << 4); }
    static Structure unpack (std::uint32_t v) { return { (ModelType) (v & 1u), (v & 2u) != 0, (v & 4u) != 0, (int) (v >> 4) }; }
};

struct PreampControls
{
    double inputDb = 0, driveDb = 0, outputDb = 0, loadOhms = 600, mix = 1;
    bool analogNoise = false;   // bruit documente des appareils
    bool invertPolarity = false, bypass = false, autoLevel = true;
};

class Preamp
{
public:
    Preamp(); ~Preamp();
    Preamp (const Preamp&) = delete; Preamp& operator= (const Preamp&) = delete;

    /** Hors temps reel, audio arrete. */
    void prepare (double sampleRate, const Structure&, const PreampControls&);
    void reset();

    void setControls (const PreampControls& c) { controls = c; }               // thread audio, avant process
    void requestStructure (const Structure& s) { wanted.store (s.pack(), std::memory_order_release); } // tout thread, sans blocage
    /** A appeler regulierement hors du thread audio : construit le moteur demande et libere les anciens. */
    void service();
    bool needsService() const { return wanted.load (std::memory_order_acquire) != built || retired.load (std::memory_order_acquire) != nullptr; }

    /** Thread audio : ni allocation, ni verrou. 1 ou 2 voies, sur place. */
    template <class Sample> void process (Sample* const* io, int channels, int samples);

    /** Latence constante, quel que soit le surechantillonnage. */
    int latency() const { return fixedLatency; }
    /** Gain de la compensation automatique, pour affichage. */
    double autoLevelDb() const { return shownAuto.load (std::memory_order_relaxed); }

private:
    static constexpr int kChunk = 64;
    struct Voice;
    std::unique_ptr<Voice> build (const Structure&) const;
    void runVoice (Voice&, const double (*in)[kChunk], double (*out)[kChunk], int n);

    std::unique_ptr<Voice> current, next; std::atomic<Voice*> pending { nullptr }, retired { nullptr };
    std::atomic<std::uint32_t> wanted { 0 }; std::uint32_t built = 0;
    PreampControls controls; double rate = 48000; int fixedLatency = 0;
    std::vector<double> dry[2], makeup; size_t dryPos = 0; size_t makeupPos = 0; bool fillMakeup = true; double staticDb = 1e9, makeupDb = 0, follow = 0; // compensation en dB, retardee comme le signal
    int preroll = 0, fadeLength = 1, fadePos = 0, prerollLength = 0; bool engineAsleep = false; int wake = 0;
    double sMix = 1, sPolarity = 1, sBypass = 0, sStatic = 1, trim = 1, trimTarget = 1, powerDry = 0, powerWet = 0, ramp = 0, slow = 0, glide = 0; int meter = 0;
    std::uint64_t seed = 0x9E3779B97F4A7C15ull; std::atomic<double> shownAuto { 0.0 };
    double noise();
};
} // namespace orion
