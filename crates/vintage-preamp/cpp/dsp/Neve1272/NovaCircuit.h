// ORION Vintage Preamp - circuit du modele NOVA (Neve 1272, carte BA283AV, dessin EX/10283 revision D).
// Categories : A documente, B mesure, C deduit, D hypothese. Numeros Pxxx : registre_parametres.csv.
#pragma once
#include "../Common/Circuit.h"

namespace orion::nova
{
enum class InputImpedance { ohms1200, ohms300 };

// Transistors. hFE et Is : D, dans la plage des fiches. fT : A, fiches modernes.
constexpr BjtModel kBC184C { 7.6e-14, 450.0, 5.0, 100.0, 1.06e-9, 5.0e-12 };   // fT 150 MHz, Cob 5 pF
constexpr BjtModel k2N3055 { 7.0e-13, 70.0, 5.0, 100.0, 63.7e-9, 400.0e-12 };  // fT 2,5 MHz ; Ccb D (fiche : 700 pF max.)

// Noyaux, grandeurs effectives : voir MISSION 01.
constexpr CoreModel k10468 { 0.0389, 8.112e-4, 6.602e-6, 0.985, 0.005, 0.0 };   // cale sur P162 et P163
constexpr CoreModel kLO1166 { 0.345, 0.345 / 45.0, 0.0345 / 45.0, 0.5, 0.02, 1.0 / (1.0 / 1.9 - 1.0 / 15.0) }; // cale sur P170 et P172

inline CoreModel linearCore (double henries) { return { 1.0e5, 1.0e5 / (3.0 * henries), 1.0, 1.0, 0.0, 0.0 }; }

struct Config
{
    InputImpedance inputImpedance = InputImpedance::ohms1200;
    bool   transformers = true;       // faux : transformateurs lineaires de meme rapport
    double quiescentCurrent = 0.070;  // A, courant de repos de T3 (A, P157)
    double sourceOhms = 200.0;        // D : source supposee
    int    saturationSubsteps = 4;    // calcul pendant l'ecretage : 4 precis, 2 economique
    double iterationBudget = 5.0;     // limiteur de calcul par bloc ; 0 : desactive, pour le rendu hors ligne
    CoreModel core10468 = k10468, coreLO1166 = kLO1166; // valeurs d'origine par defaut ; voir Tools/Calibration
};

constexpr double kPotOhms = 5000.0;       // A, R3 du 1272
constexpr double kStage1Feedback = 2200.0; // A, R17
constexpr double kStage1Shunt = 1.0 / (1.0 / 390.0 + 1.0 / 1800.0); // A, R18 et R19

/** Bloc N1 : source, 10468, etage 1. Variable 0 : resistance de gain entre T et V. */
Circuit makeBlock1 (const Config&);
/** Bloc N2 : etage 2, LO1166, charge. Variables : 0 resistance de Thevenin du potentiometre, 1 charge. */
Circuit makeBlock2 (const Config&, double trimmer);
/** Position de RV1 donnant le courant de repos demande. Hors temps reel. */
double findTrimmer (const Config&);
/** Courant de repos de T3 pour un point de repos donne. */
double outputStageCurrent (const Circuit&, const DcState&);
/** Conductance a placer entre T et V pour ajouter "drive" dB au gain de l'etage 1. */
double driveConductance (double driveDb);

constexpr int kN1Reactances = 16, kN2Reactances = 12;
constexpr double kRthNominal = 1.0 / 1.0, kLoadNominal = 1.0 / 600.0;
} // namespace orion::nova
