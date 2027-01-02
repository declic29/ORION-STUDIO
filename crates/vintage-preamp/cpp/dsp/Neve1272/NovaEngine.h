// ORION Vintage Preamp - moteur NOVA. Aucune dependance a JUCE ni a une interface.
#pragma once
#include "../Common/BlockSolver.h"
#include "../Common/Oversampler.h"
#include "NovaCircuit.h"
#include <atomic>

namespace orion::nova
{
/** Commandes continues, modifiables a tout moment depuis n'importe quel thread. */
struct Controls
{
    double inputDb = 0.0;      // niveau de la source, -24 a +24 dB
    double driveDb = 0.0;      // 0 a 30 dB de gain reel en plus dans l'etage 1, sortie reduite d'autant
    double outputDb = 0.0;     // potentiometre de 5 kohms entre les etages, -60 a 0 dB
    double loadOhms = 600.0;   // charge du secondaire, 150 a 10000 ohms
};

class Engine
{
public:
    /** 0 dBFS (crete d'une sinusoide) correspond a ce niveau a la sortie. D : convention, pas une donnee Neve. */
    static constexpr double kReferenceDbu = 18.0;

    /** Hors temps reel : alloue et calcule le point de repos.
        oversampling : 1, 2, 4 ou 8 ; releve automatiquement pour calculer a 176,4 kHz au moins. */
    void prepare (double sampleRate, int oversampling, const Config&);
    void reset();
    void setControls (const Controls&);

    /** Thread audio : ni allocation, ni verrou. 1 ou 2 voies. Entree et sortie peuvent etre les memes tampons. */
    template <class Sample> void process (const Sample* const* in, Sample* const* out, int channels, int samples);

    int latency() const { return os.latency(); }
    int oversampling() const { return os.factor(); }
    bool isSleeping() const { return sleeping; }
    double quiescentCurrent() const { return repos; }
    const SolverStats& stats1() const { return n1.stats; }
    const SolverStats& stats2() const { return n2.stats; }
    void clearStats() { n1.stats = {}; n2.stats = {}; guards = 0; }
    std::uint64_t guardCount() const { return guards; }

private:
    using N1 = BlockSolver<3, kN1Reactances, 2, 1>;
    using N2 = BlockSolver<3, kN2Reactances, 2, 2>;
    N1 n1; N2 n2; Oversampler os;
    std::atomic<double> tInput { 0.0 }, tDrive { 0.0 }, tOutput { 0.0 }, tLoad { 600.0 };
    double sInput = 0, sDrive = 0, sOutput = 0, sLoad = 0, smooth = 0.0, pot = 1.0, inGain = 1.0, outGain = 1.0, nominalGain = 0.0;
    int tick = 0, quiet = 0, sleepAfter = 0; bool sleeping = false; double repos = 0.0; std::uint64_t guards = 0;
    void applyControls (bool force);
    F64x2 frame (F64x2 x);
};
} // namespace orion::nova
