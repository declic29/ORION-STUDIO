# ORION Vintage Preamp in Orion-Studio

`cpp/dsp` is the engine of [ORION Vintage Preamp](https://github.com/declic29/Nova-Astria-AMP-Modeler), its `Source/DSP`
without a change: the circuits of NOVA (a transistor preamp with transformers) and ASTRIA (one with a discrete operational
amplifier), solved part by part. `cpp/preamp.cpp` is the C interface over its class `orion::Preamp`, without JUCE.

To follow a newer version: copy its `Source/DSP` over `cpp/dsp` and write its revision in NOTICE.

**Licence: AGPL-3.0** (`LICENSE`), the plug-in's own.
