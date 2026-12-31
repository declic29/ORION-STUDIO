// Skunk: its amplifiers, pedals, cabinets, microphones and rooms, in the order its own processor has them. Its captures
// (NAM) and loaded impulse responses are not here.
#include "guests.h"

#include "convolver.h"
#include "skunk/amps/AmpRegistry.h"
#include "skunk/dsp/Cabinet.h"
#include "skunk/dsp/CabinetIR.h"
#include "skunk/dsp/Dynamics.h"
#include "skunk/dsp/Mic.h"
#include "skunk/dsp/Pedals.h"
#include "skunk/dsp/RoomModel.h"
#include "skunk/dsp/SpeakerLoad.h"

#include <algorithm>
#include <array>
#include <atomic>
#include <condition_variable>
#include <mutex>
#include <thread>

namespace
{
/// The order the app lists the amplifiers in (the bass ones first): their places in `ampFactories()`.
constexpr int Amps[] { 11, 12, 3, 6, 13, 14, 0, 1, 2, 4, 5, 15, 7, 8, 16, 9, 10, 17, 18 };
constexpr int AmpCount = (int) std::size (Amps);
/// And the cabinets.
constexpr int Cabs[] { 10, 11, 12, 13, 14, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 16 };
constexpr int Slots = 4, Knobs = 8;

enum : size_t
{
    Amp, Input, Gate, Dual, Cab, Limit, Output,
    MicA, MicB = MicA + 6,           // on, type, position, distance, pan, phase
    Blend = MicB + 6,
    RoomOn, RoomLevel, RoomType, RoomPos,   // cabinet x, y, microphones x, y
    Bright = RoomPos + 4,
    Pedals,                          // type, on, knobs, ratio
    AmpParams = Pedals + (size_t) Slots * (Knobs + 3),
};

size_t paramCount()
{
    size_t n = AmpParams;
    for (int a : Amps) n += amp::ampFactories()[(size_t) a]()->params().size();
    return n;
}

float db (float v) noexcept { return std::pow (10.0f, v * 0.05f); }

/// A value on its way to another, in even steps.
struct Glide
{
    float now = 0.0f, to = 0.0f, step = 0.0f;
    int left = 0, length = 1;
    void prepare (double rate, double seconds, float v) { length = std::max (1, (int) (rate * seconds)); now = to = v; left = 0; }
    void set (float v) noexcept { if (v != to) { to = v; left = length; step = (to - now) / (float) length; } }
    bool moves() const noexcept { return left > 0; }
    float next() noexcept
    {
        if (left > 0) { now = --left == 0 ? to : now + step; }
        return now;
    }
};

/// The cabinets at a rate. They take a while to work out, so all that play at that rate share them.
struct Cabinets { std::vector<Impulse> all; int longest = 0; };
std::shared_ptr<const Cabinets> cabinetsAt (double rate)
{
    static std::mutex door;
    static std::vector<std::pair<double, std::shared_ptr<const Cabinets>>> known;   // the last few
    const std::lock_guard<std::mutex> hold (door);
    for (auto& [at, here] : known) if (at == rate) return here;
    auto made = std::make_shared<Cabinets>();
    for (int t = 0; t < amp::Cab::NumSpeakerCabs; ++t)
    {
        const auto ir = amp::makeCabinetIR (t, rate);
        made->longest = std::max (made->longest, (int) ir.size());
        made->all.emplace_back (ir);
    }
    if (known.size() > 2) known.erase (known.begin());
    known.emplace_back (rate, made);
    return made;
}

/// What a room sounds like, for both ears.
struct RoomSound { Impulse left, right; double seconds; };

struct Skunk final : Guest
{
    struct Model { std::unique_ptr<amp::AmpModel> left, right; size_t first = 0, count = 0; };
    std::vector<Model> models;
    std::unique_ptr<juce::dsp::Oversampling<float>> over;
    std::shared_ptr<const Cabinets> cabinets;
    std::array<Convolver, 4> cabinet;    // now, both sides; and the one before
    std::array<Convolver, 2> room;
    amp::NoiseGate gate[2];
    amp::PedalBoard board[2];
    amp::Cabinet line[2];
    amp::SpeakerLoad load[2];
    amp::MicFilter mics[2][2];
    amp::Compressor limiter;
    Glide in, out, ambience;
    std::vector<float> work[2], fade[2], scratch[2];
    double rate = 48000.0;
    int block = 512, current = 0, previous = -1, fadeAt = 0, fadeLength = 1;
    int cab = 0, playing = -1, before = -1, cabFade = 0, cabFadeLength = 1, dip = 0, dipLength = 240;
    float dipGain = 1.0f, micGain[4] { 1.0f, 1.0f, 0.0f, 0.0f };
    bool dualWas = false, roomHeard = false;

    // A room is built by a thread of its own, and handed over whole.
    std::thread builder;
    std::mutex door;
    std::condition_variable bell;
    bool leave = false;
    std::array<float, 6> asked {};
    std::atomic<RoomSound*> fresh { nullptr }, old { nullptr };
    RoomSound* playingRoom = nullptr;
    std::atomic<double> ring { 0.0 };

    Skunk() : Guest (paramCount())
    {
        size_t at = AmpParams;
        for (int a : Amps)
        {
            Model m { amp::ampFactories()[(size_t) a](), amp::ampFactories()[(size_t) a](), at, 0 };
            m.count = m.left->params().size();
            at += m.count;
            models.push_back (std::move (m));
        }
    }
    ~Skunk() override
    {
        stop();
        delete fresh.exchange (nullptr); delete old.exchange (nullptr); delete playingRoom;
    }
    void stop()
    {
        { std::lock_guard<std::mutex> hold (door); leave = true; }
        bell.notify_all();
        if (builder.joinable()) builder.join();
        leave = false;
    }

    int cabWanted() const noexcept { return Cabs[(size_t) std::clamp (choice (Cab), 0, (int) std::size (Cabs) - 1)]; }
    static int speaker (int c) noexcept { return c == amp::Cab::LineOut ? amp::Cab::Closed4x12 : c; }
    std::array<float, 6> roomKey() const noexcept { return { (float) choice (RoomType), (float) speaker (cabWanted()), v (RoomPos), v (RoomPos + 1), v (RoomPos + 2), v (RoomPos + 3) }; }

    RoomSound* build (const std::array<float, 6>& key) const
    {
        const auto& all = amp::roomTypes();
        const auto& spec = all[(size_t) std::clamp ((int) key[0], 0, (int) all.size() - 1)];
        const int c = (int) key[1];
        float pos[4];
        for (int i = 0; i < 4; ++i) pos[i] = std::clamp (key[(size_t) i + 2], 0.0f, 1.0f);
        const auto ir = amp::makeRoomIR (spec, amp::placementFromNormalised (spec, amp::cabRadiationFor (c), pos), c, rate);
        // Never longer than the convolvers have taken memory for.
        const size_t n = std::min (ir.left.size(), (size_t) longest());
        return new RoomSound { Impulse (std::vector<float> (ir.left.begin(), ir.left.begin() + (std::ptrdiff_t) n)),
                               Impulse (std::vector<float> (ir.right.begin(), ir.right.begin() + (std::ptrdiff_t) n)), (double) n / rate };
    }
    int longest() const noexcept { return (int) (rate * 4.0); }
    void work_()
    {
        std::unique_lock<std::mutex> hold (door);
        while (! leave)
        {
            // Looks every so often as well: the audio thread only leaves word, and wakes nobody.
            bell.wait_for (hold, std::chrono::milliseconds (40));
            if (leave) break;
            delete old.exchange (nullptr);
            if (! pending.exchange (false)) continue;
            std::array<float, 6> key;
            for (size_t i = 0; i < key.size(); ++i) key[i] = word[i].load();
            hold.unlock();
            RoomSound* made = nullptr;
            try { made = build (key); } catch (...) {}
            hold.lock();
            if (made != nullptr) { ring = made->seconds; delete fresh.exchange (made); }
        }
    }
    std::array<std::atomic<float>, 6> word {};
    std::atomic<bool> pending { false };

    void prepare (double sampleRate, int size, int) override
    {
        stop();
        rate = sampleRate;
        block = std::clamp (size, 32, 4096);
        over = std::make_unique<juce::dsp::Oversampling<float>> (2);
        // The amplifiers are worked out at about 192 kHz, whatever the session's rate.
        const int stages = rate < 60000.0 ? 2 : rate < 120000.0 ? 1 : 0;
        for (int i = 0; i < stages; ++i)
        {
            const float width = i == 0 ? 0.12f : 0.25f;
            over->addOversamplingStage (juce::dsp::Oversampling<float>::filterHalfBandFIREquiripple, width, -70.0f, width, -70.0f);
        }
        over->initProcessing ((size_t) block);
        const double fast = rate * (1 << stages);
        for (auto& m : models) { m.left->prepare (fast, block << stages); m.right->prepare (fast, block << stages); }
        pushPedals();
        for (auto& b : board) b.prepare (fast);
        for (int c = 0; c < 2; ++c)
        {
            work[c].assign ((size_t) block, 0.0f); scratch[c].assign ((size_t) block, 0.0f); fade[c].assign ((size_t) block * 4, 0.0f);
            gate[c].prepare (rate); line[c].prepare (rate); load[c].prepare (rate);
            for (auto& m : mics[c]) m.prepare (rate);
        }
        limiter.prepare (rate);
        limiter.set (-3.0f, 0.0f, 20.0f, 0.002f, 0.1f);
        in.prepare (rate, 0.02, db (v (Input)));
        out.prepare (rate, 0.02, db (v (Output)));
        ambience.prepare (rate, 0.05, 0.0f);
        cabinets = cabinetsAt (rate);
        for (auto& c : cabinet) c.prepare (cabinets->longest);
        for (auto& r : room) r.prepare (longest());
        fadeLength = (int) (0.03 * fast);
        cabFadeLength = std::max (1, (int) (0.02 * rate));
        dipLength = std::max (1, (int) (0.005 * rate));
        delete fresh.exchange (nullptr); delete old.exchange (nullptr); delete playingRoom;
        playingRoom = nullptr;
        asked = roomKey();
        if (on (RoomOn)) { playingRoom = build (asked); ring = playingRoom->seconds; }
        else asked[0] = -1.0f;
        clear();
        builder = std::thread ([this] { work_(); });
    }
    /// Back to silence.
    void clear() noexcept
    {
        for (auto& m : models) { m.left->reset(); m.right->reset(); }
        for (auto& b : board) b.reset();
        for (auto& c : cabinet) c.reset();
        for (auto& r : room) r.reset();
        for (int c = 0; c < 2; ++c) { gate[c].reset(); line[c].reset(); load[c].reset(); for (auto& m : mics[c]) m.reset(); }
        limiter.reset();
        if (over) over->reset();
        current = std::clamp (choice (Amp), 0, AmpCount - 1);
        previous = -1; cab = -1; playing = before = -1; cabFade = 0; dip = 0; dipGain = 1.0f; dualWas = false; roomHeard = false;
        targets (micGain);
    }
    void reset() override { clear(); }
    int latency() const override { return over ? (int) std::lround (over->getLatencyInSamples()) : 0; }
    double tail() const override { return on (RoomOn) ? ring.load() : 0.1; }

    void pushPedals() noexcept
    {
        for (int i = 0; i < Slots; ++i)
        {
            const size_t at = Pedals + (size_t) i * (Knobs + 3);
            for (auto& b : board) b.slot[i].set (choice (at), on (at + 1), &values[at + 2], choice (Bright), choice (at + 2 + Knobs));
        }
    }
    void pushAmp (int i) noexcept
    {
        auto& m = models[(size_t) i];
        for (size_t k = 0; k < m.count; ++k) { m.left->setParam ((int) k, v (m.first + k)); m.right->setParam ((int) k, v (m.first + k)); }
    }

    void process (float* left, float* right, const float*, const float*, int frames) override
    {
        in.set (db (v (Input)));
        out.set (db (v (Output)));
        for (auto& g : gate) g.setThresholdDb (v (Gate));
        const bool dual = on (Dual) && right != nullptr;
        if (dual && ! dualWas) { gate[1].reset(); board[1].reset(); for (auto& m : models) m.right->reset(); }
        dualWas = dual;
        float peakIn = 0.0f, peakOut = 0.0f;
        for (int start = 0; start < frames;)
        {
            const int n = std::min (dipNeeded() ? std::min (64, block) : block, frames - start);
            float* l = work[0].data();
            float* r = work[1].data();
            for (int i = 0; i < n; ++i)
            {
                const float a = left[start + i], b = right != nullptr ? right[start + i] : a;
                l[i] = dual ? a : 0.5f * (a + b);
                r[i] = dual ? b : l[i];
                peakIn = std::max (peakIn, std::max (std::abs (l[i]), std::abs (r[i])));
            }
            chunk (l, r, n, dual);
            for (int i = 0; i < n; ++i)
            {
                peakOut = std::max (peakOut, std::max (std::abs (l[i]), std::abs (r[i])));
                if (right != nullptr) { left[start + i] = l[i]; right[start + i] = r[i]; }
                else left[start + i] = 0.5f * (l[i] + r[i]);
            }
            start += n;
        }
        meters[0] = peakIn; meters[1] = peakOut;
        meters[2] = gate[0].isEnabled() ? gate[0].getGain() : -1.0f;
        for (int i = 0; i < Slots; ++i) meters[3 + i] = board[0].slot[i].gainReductionDb();
        meters[7] = limiter.gainReductionDb();
    }

    bool dipNeeded() const noexcept
    {
        const int want = cabWanted();
        return dip != 0 || (cab >= 0 && want != cab && ! (amp::cabHasIR (want) && amp::cabHasIR (cab)));
    }

    void run (int i, float* l, float* r, int n, bool dual) noexcept
    {
        auto& m = models[(size_t) i];
        if (dual) { m.left->process (l, n); m.right->process (r, n); }
        else if (m.left->isStereo()) m.left->processStereo (l, r, n);
        else { m.left->process (l, n); std::copy (l, l + n, r); }
    }

    void chunk (float* l, float* r, int n, bool dual)
    {
        for (int i = 0; i < n; ++i)
        {
            const float g = in.next();
            l[i] = gate[0].process (l[i] * g);
            r[i] = dual ? gate[1].process (r[i] * g) : l[i];
        }
        const int chosen = std::clamp (choice (Amp), 0, AmpCount - 1);
        if (chosen != current)
        {
            previous = current; current = chosen; fadeAt = 0;
            models[(size_t) current].left->reset(); models[(size_t) current].right->reset();
        }
        const int want = cabWanted();
        if (cab < 0) cab = want;
        if (want != cab && dip == 0) { if (amp::cabHasIR (want) && amp::cabHasIR (cab)) cab = want; else dip = 1; }
        for (auto& m : models) { m.left->setSpeaker (cab); m.right->setSpeaker (cab); }

        float* both[2] { l, r };
        juce::dsp::AudioBlock<float> io (both, 2, (size_t) n);
        auto up = over->processSamplesUp (io);
        float* ul = up.getChannelPointer (0);
        float* ur = up.getChannelPointer (1);
        const int un = (int) up.getNumSamples();
        pushPedals();
        if (! board[0].idle()) { board[0].process (ul, un); if (! dual) std::copy (ul, ul + un, ur); }
        if (dual && ! board[1].idle()) board[1].process (ur, un);
        pushAmp (current);
        if (previous >= 0)
        {
            pushAmp (previous);
            std::copy (ul, ul + un, fade[0].begin()); std::copy (ur, ur + un, fade[1].begin());
            run (previous, fade[0].data(), fade[1].data(), un, dual);
            run (current, ul, ur, un, dual);
            for (int i = 0; i < un; ++i)
            {
                const float g = std::min (1.0f, (float) fadeAt++ / (float) fadeLength);
                ul[i] = ul[i] * g + fade[0][(size_t) i] * (1.0f - g);
                ur[i] = ur[i] * g + fade[1][(size_t) i] * (1.0f - g);
            }
            if (fadeAt >= fadeLength) previous = -1;
        }
        else run (current, ul, ur, un, dual);
        over->processSamplesDown (io);

        speakers (l, r, n);
        microphones (l, r, n);
        if (dip != 0)
        {
            const float step = 1.0f / (float) dipLength;
            for (int i = 0; i < n; ++i)
            {
                dipGain = dip == 1 ? std::max (0.0f, dipGain - step) : std::min (1.0f, dipGain + step);
                l[i] *= dipGain; r[i] *= dipGain;
            }
            if (dip == 1 && dipGain <= 0.0f) { cab = want; dip = 2; }
            else if (dip == 2 && dipGain >= 1.0f) dip = 0;
        }
        around (l, r, n);
        const bool holds = on (Limit);
        for (int i = 0; i < n; ++i)
        {
            const float g = out.next();
            l[i] *= g; r[i] *= g;
            if (holds) limiter.processLinked (l[i], r[i]);
        }
    }

    void speakers (float* l, float* r, int n) noexcept
    {
        line[0].setType (cab); line[1].setType (cab);
        const auto& m = *models[(size_t) current].left;
        if (cab != amp::Cab::LineOut && ! m.drivesSpeakerLoad() && load[0].configure (m.outputDamping(), cab) && load[1].configure (m.outputDamping(), cab))
            for (int i = 0; i < n; ++i) { l[i] = load[0].process (l[i]); r[i] = load[1].process (r[i]); }
        if (! amp::cabHasIR (cab))
        {
            playing = before = -1;
            for (int i = 0; i < n; ++i) { l[i] = line[0].process (l[i]); r[i] = line[1].process (r[i]); }
            return;
        }
        if (cab != playing)
        {
            before = playing; playing = cab;
            std::swap (cabinet[0], cabinet[2]); std::swap (cabinet[1], cabinet[3]);
            cabinet[0].reset(); cabinet[1].reset();
            cabFade = before >= 0 ? cabFadeLength : 0;
        }
        const bool fades = cabFade > 0 && before >= 0;
        if (fades)
        {
            cabinet[2].process (cabinets->all[(size_t) before], l, scratch[0].data(), n);
            cabinet[3].process (cabinets->all[(size_t) before], r, scratch[1].data(), n);
        }
        cabinet[0].process (cabinets->all[(size_t) playing], l, l, n);
        cabinet[1].process (cabinets->all[(size_t) playing], r, r, n);
        if (! fades) return;
        for (int i = 0; i < n; ++i)
        {
            const float t = std::clamp (1.0f - (float) (cabFade - i) / (float) cabFadeLength, 0.0f, 1.0f);
            l[i] = l[i] * t + scratch[0][(size_t) i] * (1.0f - t);
            r[i] = r[i] * t + scratch[1][(size_t) i] * (1.0f - t);
        }
        cabFade -= n;
        if (cabFade <= 0) before = -1;
    }

    /// How much of each microphone goes to each side.
    void targets (float* to) const noexcept
    {
        const float blend = v (Blend) * 0.01f;
        for (int m = 0; m < 2; ++m)
        {
            const size_t at = m == 0 ? MicA : MicB;
            const float w = (m == 0 ? 1.0f - blend : blend) * (on (at) ? 1.0f : 0.0f) * (on (at + 5) ? -1.0f : 1.0f);
            const float pan = std::clamp (v (at + 4) * 0.01f, -1.0f, 1.0f);
            to[m * 2] = w * (pan > 0.0f ? 1.0f - pan : 1.0f);
            to[m * 2 + 1] = w * (pan < 0.0f ? 1.0f + pan : 1.0f);
        }
        for (int c = 0; c < 2; ++c)
        {
            const float sum = std::abs (to[c]) + std::abs (to[2 + c]);
            if (sum > 1.0e-6f && sum < 1.0f) { const float k = std::min (2.0f, 1.0f / sum); to[c] *= k; to[2 + c] *= k; }
        }
        // Both off: the cabinet as it is.
        if (! on (MicA) && ! on (MicB)) { to[0] = to[1] = 1.0f; to[2] = to[3] = 0.0f; }
    }

    void microphones (float* l, float* r, int n)
    {
        const int cone = amp::coneInchesForCab (cab);
        const amp::MicSettings a { choice (MicA + 1), v (MicA + 2), v (MicA + 3), cone }, b { choice (MicB + 1), v (MicB + 2), v (MicB + 3), cone };
        float to[4];
        targets (to);
        auto plain = [] (const float* g) { return g[0] == 1.0f && g[1] == 1.0f && g[2] == 0.0f && g[3] == 0.0f; };
        const bool none = ! on (MicA) && ! on (MicB);
        if (cab == amp::Cab::LineOut || none || (a.isReference() && plain (to) && plain (micGain)))
        {
            std::copy (to, to + 4, micGain);
            for (auto& side : mics) for (auto& m : side) m.reset();
            return;
        }
        mics[0][0].configure (a); mics[1][0].configure (a, false, &mics[0][0]);
        mics[0][1].configure (b); mics[1][1].configure (b, false, &mics[0][1]);
        for (int i = 0; i < n; ++i)
        {
            const float t = (float) (i + 1) / (float) n;
            auto g = [&] (int k) { return micGain[k] + (to[k] - micGain[k]) * t; };
            const float al = mics[0][0].process (l[i]), ar = mics[1][0].process (r[i]), bl = mics[0][1].process (l[i]), br = mics[1][1].process (r[i]);
            l[i] = al * g (0) + bl * g (2);
            r[i] = ar * g (1) + br * g (3);
        }
        std::copy (to, to + 4, micGain);
    }

    /// The room microphones.
    void around (float* l, float* r, int n) noexcept
    {
        const bool wants = on (RoomOn) && cab != amp::Cab::LineOut;
        if (wants)
        {
            const auto key = roomKey();
            if (key != asked)
            {
                asked = key;
                for (size_t i = 0; i < key.size(); ++i) word[i] = key[i];
                pending = true;
            }
        }
        // A new room comes in when the last one is out of the way.
        if (old.load() == nullptr)
            if (auto* next = fresh.exchange (nullptr)) { old = playingRoom; playingRoom = next; }
        ambience.set (wants && playingRoom != nullptr ? amp::kRoomGainRef * db (v (RoomLevel)) : 0.0f);
        if (playingRoom != nullptr && (wants || ambience.moves()))
        {
            float* a = scratch[0].data();
            float* b = scratch[1].data();
            for (int i = 0; i < n; ++i) a[i] = b[i] = 0.5f * (l[i] + r[i]);
            room[0].process (playingRoom->left, a, a, n);
            room[1].process (playingRoom->right, b, b, n);
            for (int i = 0; i < n; ++i) { const float g = ambience.next(); l[i] += g * a[i]; r[i] += g * b[i]; }
            roomHeard = true;
        }
        else if (roomHeard) { room[0].reset(); room[1].reset(); roomHeard = false; }
    }
};
} // namespace

Guest* newSkunk() { return new Skunk(); }
