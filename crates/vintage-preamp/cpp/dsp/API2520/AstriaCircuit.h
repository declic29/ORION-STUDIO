// ORION Vintage Preamp - circuit du modele ASTRIA : AP2622, 2520 et AP2503, d'apres le schema "Mic Preamp Schematic" du 312 (P209 a P216).
// Categories : A documente, B mesure, C deduit, D hypothese. Numeros Pxxx : registre_parametres.csv.
// Le 2520 isole ses deux transformateurs : trois etages en cascade, resolus l'un apres l'autre.
#pragma once
#include "../Transformers/TransformerStage.h"
#include "MacroSolver.h"

namespace orion::astria
{
enum class InputImpedance { ohms150, ohms600 };      // primaires de l'AP2622 en parallele ou en serie
enum class OutputRatio { one = 1, two = 2, three = 3 }; // enroulements secondaires de l'AP2503 en serie

// 2520, alimentation +/- 16 V.
constexpr double kInternalCap = 100e-12;  // D : valeur d'echelle sans effet sur le son
constexpr double kGainBandwidth = 50e6;   // A, P085
constexpr double kOpenLoopGain = 316228.0; // A, P084 : 110 dB, valeur minimale de la fiche
constexpr double kSlewRate = 3.0e6;       // C : pleine puissance a 40 kHz (P086), interpolee entre P114 et P115
constexpr double kTwoPi = 6.283185307179586;
constexpr OpAmpModel k2520 { kTwoPi * kGainBandwidth * kInternalCap, kSlewRate * kInternalCap,
                             12.5,        // C : calee sur 3 % a +30 dBm, rapport 1:3 (P113)
                             0.1,         // D : aucune forme d'ecretage n'est publiee
                             7.58e-8, 1.28e-7, // C : calees sur H2 et H3 a gain maximal de la reedition 2020 (P202), 1 kHz et +4 dBu supposes
                             0.3 };       // C : retrouve aussi H4 et H5 de P202 ; evolution avec le niveau non publiee

constexpr double kFeedbackOhms = 20000.0; // A, P209 (R3)
constexpr double kMinimumGainOhms = 200.0; // A, P211 (R2)
constexpr double kOffsetVolts = 0.004;    // A, P095 : decalage typique du 2520, applique a l'AP2503 par la liaison directe
constexpr double kBaseGainDb = 35.0;      // D : reglage par defaut, a 30 dB du maximum documente de 65 dB (P110)

// Noyaux, grandeurs effectives ramenees au primaire.
// AP2503 : flux calcule (287 spires, tole EI-625, 2,0 T) ; forme calee sur P111, P112 et l'ordre de grandeur de P205.
constexpr double kIron2503 = 3.2, kTotal2503 = 0.6;
constexpr CoreModel kAP2503 { 0.144, 0.144 / (3.0 * kIron2503), 0.130 * 0.144 / (3.0 * kIron2503), 0.81, 1.44e-3, 1.0 / (1.0 / kTotal2503 - 1.0 / kIron2503) };
// AP2622, primaires en serie : donnees du remplacant Sowter 9820 (P217 a P219), forme du mumetal empruntee au Jensen JT-13K7-A.
constexpr CoreModel kAP2622 { 0.0293, 0.0293 / (3.0 * 17.0), 0.00814 * 0.0293 / (3.0 * 17.0), 0.985, 0.0027, 0.0 };

/** Parametres ajustables d'apres des mesures. Les constantes ci-dessus restent les valeurs d'origine. */
struct Calibration { OpAmpModel opamp = k2520; CoreModel ap2503 = kAP2503, ap2622 = kAP2622; };

struct Config
{
    InputImpedance inputImpedance = InputImpedance::ohms150;
    OutputRatio    outputRatio = OutputRatio::three;
    double         sourceOhms = 150.0; // figure 1 de la fiche ; la meme source sert aux deux branchements
    bool           transformers = true; // faux : transformateurs ideaux
    Calibration    calibration;       // valeurs d'origine par defaut ; voir Tools/Calibration
};

constexpr int kInputReactances = 1, kAmpReactances = 3, kOutputReactances = 0;
constexpr double kLoadNominal = 1.0 / 600.0, kGainNominal = 1.0 / kMinimumGainOhms;
using InputStage = TransformerStage<kInputReactances, 0>;
using AmpStage = MacroSolver<kAmpReactances, 1>;
using OutputStage = TransformerStage<kOutputReactances, 1>;

Circuit makeInput (const Config&);
/** Variable 0 : resistance totale de gain (R2 et ajustement externe). */
Circuit makeAmp();
/** Variable 0 : charge. */
Circuit makeOutput (const Config&);
/** Courant continu de l'AP2503 du au decalage du 2520. */
double outputDc (const Config&);
/** Gain total par defaut : 6 dB de moins avec les primaires en serie, le 2520 gardant le meme gain. */
inline double baseGainDb (const Config& c) { return c.inputImpedance == InputImpedance::ohms600 ? kBaseGainDb - 6.0206 : kBaseGainDb; }
/** Charge minimale documentee pour ce rapport (A : 75, 300 ou 600 ohms). */
double minimumLoad (OutputRatio);
/** Conductance de gain donnant un gain total voulu sur 600 ohms, en dB, source comprise. */
double gainConductance (const Config&, double totalGainDb);
} // namespace orion::astria
