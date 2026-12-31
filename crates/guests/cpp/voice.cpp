// This Is The Voice: its whole engine.
#include "guests.h"

#include "this-is-the-voice/engine/Engine.hpp"

#include <algorithm>
#include <memory>

namespace
{
struct Voice final : Guest
{
    titv::Engine engine;
    /// The gain its Auto Level came to, and how often it did.
    float asked = 0.0f, times = 0.0f;

    Voice() : Guest (titv::kParamCount) {}

    void push() noexcept
    {
        if (! changed) return;
        changed = false;
        for (uint32_t i = 0; i < titv::kParamCount; ++i) engine.setParameter (static_cast<titv::Param> (i), values[i]);
    }
    void prepare (double rate, int block, int) override
    {
        push();
        engine.prepare (rate, (uint32_t) std::max (1, block));
        engine.reset();
    }
    void reset() override { engine.reset(); }
    void tempo (double bpm) override { engine.setTempo (bpm, bpm > 0.0); }
    double tail() const override { return engine.tailSeconds(); }
    void act (int what) override
    {
        switch (what)
        {
            case 1: engine.autoLevel().start(); break;
            case 2: engine.autoLevel().cancel(); break;
            case 3: engine.requestSlowInputRamp(); break;
            case 4: engine.inputMeter().clearClip(); engine.outputMeter().clearClip(); break;
            default: break;
        }
    }
    void process (float* l, float* r, const float*, const float*, int frames) override
    {
        push();
        const float* in[2] { l, r };
        float* out[2] { l, r };
        const uint32_t channels = r != nullptr ? 2 : 1;
        engine.process (in, channels, out, channels, (uint32_t) frames);
        auto& a = engine.autoLevel();
        if (a.state() == titv::dsp::AutoLevel::State::Done)
        {
            const auto& input = titv::info (titv::Param::InputGainDb);
            asked = titv::dsp::AutoLevel::gainFor (a.takeResult(), input.min, input.max);
            times += 1.0f;
        }
        meters[0] = engine.compressorReductionDb(); meters[1] = engine.deEsserReductionDb(); meters[2] = engine.duckActivity();
        meters[3] = a.state() == titv::dsp::AutoLevel::State::Listening ? 1.0f : 0.0f; meters[4] = a.progress();
        meters[5] = asked; meters[6] = times;
        meters[7] = engine.inputMeter().rms(); meters[8] = engine.inputMeter().peak(); meters[9] = engine.inputMeter().clipped() ? 1.0f : 0.0f;
        meters[10] = engine.outputMeter().rms(); meters[11] = engine.outputMeter().peak(); meters[12] = engine.outputMeter().clipped() ? 1.0f : 0.0f;
        meters[13] = (float) engine.tempo();
    }
};
} // namespace

Guest* newVoice() { return new Voice(); }
