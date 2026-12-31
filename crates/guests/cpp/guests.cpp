// The C interface of the guests, for src/ffi.rs.
#include "guests.h"

#include <algorithm>
#include <cstring>

extern "C" {
Guest* orion_guest_new (int kind)
{
    try
    {
        switch (kind)
        {
            case 0: return newTubeChannel();
            case 1: return newVoice();
            case 2: return newMastering();
            default: return nullptr;
        }
    }
    catch (...) { return nullptr; }
}
void orion_guest_free (Guest* g) { delete g; }
int orion_guest_prepare (Guest* g, double rate, int block, int channels)
{
    try { g->prepare (rate, block, channels); return 1; }
    catch (...) { return 0; }
}
void orion_guest_reset (Guest* g) { g->reset(); }
void orion_guest_set (Guest* g, int index, float value) { if (index >= 0) g->set ((size_t) index, value); }
void orion_guest_process (Guest* g, float* l, float* r, const float* kl, const float* kr, int frames) { if (frames > 0) g->process (l, r, kl, kr, frames); }
int orion_guest_latency (const Guest* g) { return g->latency(); }
double orion_guest_tail (const Guest* g) { return g->tail(); }
void orion_guest_tempo (Guest* g, double bpm) { g->tempo (bpm); }
void orion_guest_act (Guest* g, int what) { g->act (what); }
void orion_guest_meters (const Guest* g, float* out, int n) { std::memcpy (out, g->meters, sizeof (float) * (size_t) std::clamp (n, 0, (int) Guest::Meters)); }
}
