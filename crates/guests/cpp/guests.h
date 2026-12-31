// What every guest effect is to the app: a chain of its author's own code behind one small interface.
#pragma once

#include <cstddef>
#include <vector>

struct Guest
{
    virtual ~Guest() = default;
    /// Makes it ready: the only one that takes memory.
    virtual void prepare (double rate, int block, int channels) = 0;
    virtual void reset() = 0;
    /// Parameter `index` of the list the app has of it is `value` from the next block on.
    void set (size_t index, float value) { if (index < values.size()) { values[index] = value; changed = true; } }
    /// In place. `right` and the key may be null.
    virtual void process (float* left, float* right, const float* keyLeft, const float* keyRight, int frames) = 0;
    virtual int latency() const { return 0; }
    /// How long it sounds on after its input, in seconds.
    virtual double tail() const { return 0.0; }
    virtual void tempo (double) {}
    /// Something its window asks for, from any thread.
    virtual void act (int) {}

    /// What its window shows, written as it plays.
    static constexpr size_t Meters = 32;
    float meters[Meters] {};

protected:
    explicit Guest (size_t params) : values (params, 0.0f) {}
    float v (size_t i) const { return values[i]; }
    bool on (size_t i) const { return values[i] > 0.5f; }
    int choice (size_t i) const { return (int) (values[i] + 0.5f); }
    std::vector<float> values;
    bool changed = true;
};

Guest* newTubeChannel();
Guest* newVoice();
Guest* newMastering();
Guest* newSkunk();
