// The C interface of the guests, for src/ffi.rs.
#include "guests.h"

#include <algorithm>
#include <cstdint>
#include <cstring>

#if defined(__SSE2__) || defined(_M_X64) || defined(_M_AMD64)
 #include <xmmintrin.h>
#endif

namespace
{
/// Numbers too small to hear count as 0 while a block is worked out: they take a processor ten times as long.
struct NoDenormals
{
#if defined(__SSE2__) || defined(_M_X64) || defined(_M_AMD64)
    unsigned was = _mm_getcsr();
    NoDenormals() noexcept { _mm_setcsr (was | 0x8040u); }
    ~NoDenormals() { _mm_setcsr (was); }
#elif defined(__aarch64__)
    std::uint64_t was = 0;
    NoDenormals() noexcept { asm volatile ("mrs %0, fpcr" : "=r" (was)); asm volatile ("msr fpcr, %0" : : "r" (was | (1ull << 24))); }
    ~NoDenormals() { asm volatile ("msr fpcr, %0" : : "r" (was)); }
#else
    NoDenormals() noexcept {}
    ~NoDenormals() {}
#endif
};
} // namespace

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
            case 3: return newSkunk();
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
void orion_guest_process (Guest* g, float* l, float* r, const float* kl, const float* kr, int frames)
{
    const NoDenormals off;
    if (frames > 0) g->process (l, r, kl, kr, frames);
}
int orion_guest_latency (const Guest* g) { return g->latency(); }
double orion_guest_tail (const Guest* g) { return g->tail(); }
void orion_guest_tempo (Guest* g, double bpm) { g->tempo (bpm); }
void orion_guest_act (Guest* g, int what) { g->act (what); }
void orion_guest_meters (const Guest* g, float* out, int n) { std::memcpy (out, g->meters, sizeof (float) * (size_t) std::clamp (n, 0, (int) Guest::Meters)); }
}
