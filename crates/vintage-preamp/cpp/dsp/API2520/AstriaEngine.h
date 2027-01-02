// ORION Vintage Preamp - moteur ASTRIA. Aucune dependance a JUCE ni a une interface.
#pragma once
#include "../Common/Oversampler.h"
#include "AstriaCircuit.h"
#include <atomic>

namespace orion::astria
{
/** Commandes continues, modifiables a tout moment depuis n'importe quel thread. */
struct Controls
{
    double inputDb = 0.0;     // niveau de la source, -24 a +24 dB
    double driveDb = 0.0;     // 0 a 30 dB de gain reel en plus dans le 2520 (35 a 65 dB au total), sortie reduite d'autant
    double outputDb = 0.0;    // niveau apres le transformateur, -60 a 0 dB ; le 312 n'a pas de potentiometre
    double loadOhms = 600.0;  // charge du secondaire, du minimum documente a 10000 ohms
};

class Engine
{
public:
    static constexpr double kReferenceDbu = 18.0; // 0 dBFS a la sortie. D : convention ORION, commune a NOVA

    /** Hors temps reel. oversampling : 1, 2, 4 ou 8 ; releve automatiquement pour calculer a 176,4 kHz au moins. */
    void prepare (double sampleRate, int oversampling, const Config&);
    void reset();
    void setControls (const Controls&);

    /** Thread audio : ni allocation, ni verrou. 1 ou 2 voies. Entree et sortie peuvent etre les memes tampons. */
    template <class Sample> void process (const Sample* const* in, Sample* const* out, int channels, int samples);

    int latency() const { return os.latency(); }
    int oversampling() const { return os.factor(); }
    bool isSleeping() const { return sleeping; }
    std::uint64_t failures() const { return input.stats.failures + amp.stats.failures + output.stats.failures; }
    int worstIterations() const;
    void clearStats() { input.stats = {}; amp.stats = {}; output.stats = {}; guards = 0; }
    std::uint64_t guardCount() const { return guards; }

private:
    InputStage input; AmpStage amp; OutputStage output; Oversampler os; Config config;
    std::atomic<double> tInput { 0.0 }, tDrive { 0.0 }, tOutput { 0.0 }, tLoad { 600.0 };
    double sInput = 0, sDrive = 0, sOutput = 0, sLoad = 0, smooth = 0.0, inGain = 1.0, outGain = 1.0, offset = 0.0;
    int tick = 0, quiet = 0, sleepAfter = 0; bool sleeping = false; std::uint64_t guards = 0;
    void applyControls (bool force);
    F64x2 frame (F64x2 x);
};
} // namespace orion::astria
