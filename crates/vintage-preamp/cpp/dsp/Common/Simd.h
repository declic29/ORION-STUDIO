// ORION Vintage Preamp - deux voies double precision traitees ensemble.
// SSE2 sur x86 (MSVC, GCC, Clang), repli scalaire ailleurs (ARM, etc.).
#pragma once
#include <cmath>
#include <cstdint>
#include <cstring>

#if !defined(ORION_FORCE_SCALAR) && (defined(__SSE2__) || defined(_M_X64) || (defined(_M_IX86_FP) && _M_IX86_FP >= 2))
 #define ORION_SSE2 1
 #include <emmintrin.h>
 #if defined(__FMA__) || defined(__AVX2__)
  #include <immintrin.h>
 #endif
#else
 #define ORION_SSE2 0
#endif

namespace orion
{
#if ORION_SSE2
struct F64x2
{
    __m128d v;
    F64x2() : v (_mm_setzero_pd()) {}
    F64x2 (__m128d x) : v (x) {}
    F64x2 (double x) : v (_mm_set1_pd (x)) {}
    F64x2 (double a, double b) : v (_mm_set_pd (b, a)) {}
    double get (int i) const { alignas (16) double t[2]; _mm_store_pd (t, v); return t[i]; }
    void set (int i, double x) { alignas (16) double t[2]; _mm_store_pd (t, v); t[i] = x; v = _mm_load_pd (t); }
};
inline F64x2 operator+ (F64x2 a, F64x2 b) { return _mm_add_pd (a.v, b.v); }
inline F64x2 operator- (F64x2 a, F64x2 b) { return _mm_sub_pd (a.v, b.v); }
inline F64x2 operator* (F64x2 a, F64x2 b) { return _mm_mul_pd (a.v, b.v); }
inline F64x2 operator/ (F64x2 a, F64x2 b) { return _mm_div_pd (a.v, b.v); }
inline F64x2 operator- (F64x2 a) { return _mm_xor_pd (a.v, _mm_set1_pd (-0.0)); }
inline F64x2 operator< (F64x2 a, F64x2 b) { return _mm_cmplt_pd (a.v, b.v); }
inline F64x2 operator> (F64x2 a, F64x2 b) { return _mm_cmpgt_pd (a.v, b.v); }
inline F64x2 operator<= (F64x2 a, F64x2 b) { return _mm_cmple_pd (a.v, b.v); }
inline F64x2 operator& (F64x2 a, F64x2 b) { return _mm_and_pd (a.v, b.v); }
inline F64x2 operator| (F64x2 a, F64x2 b) { return _mm_or_pd (a.v, b.v); }
inline F64x2 select (F64x2 m, F64x2 a, F64x2 b) { return _mm_or_pd (_mm_and_pd (m.v, a.v), _mm_andnot_pd (m.v, b.v)); }
inline int   maskBits (F64x2 m) { return _mm_movemask_pd (m.v); }
inline F64x2 vmin (F64x2 a, F64x2 b) { return _mm_min_pd (a.v, b.v); }
inline F64x2 vmax (F64x2 a, F64x2 b) { return _mm_max_pd (a.v, b.v); }
inline F64x2 vabs (F64x2 a) { return _mm_andnot_pd (_mm_set1_pd (-0.0), a.v); }
inline F64x2 vsqrt (F64x2 a) { return _mm_sqrt_pd (a.v); }
 #if defined(__FMA__) || defined(__AVX2__)
inline F64x2 madd (F64x2 a, F64x2 b, F64x2 c) { return _mm_fmadd_pd (a.v, b.v, c.v); }   // a*b + c
inline F64x2 nmadd (F64x2 a, F64x2 b, F64x2 c) { return _mm_fnmadd_pd (a.v, b.v, c.v); } // c - a*b
 #else
inline F64x2 madd (F64x2 a, F64x2 b, F64x2 c) { return a * b + c; }
inline F64x2 nmadd (F64x2 a, F64x2 b, F64x2 c) { return c - a * b; }
 #endif
#else
struct F64x2
{
    double d[2];
    F64x2() : d { 0.0, 0.0 } {}
    F64x2 (double x) : d { x, x } {}
    F64x2 (double a, double b) : d { a, b } {}
    double get (int i) const { return d[i]; }
    void set (int i, double x) { d[i] = x; }
};
namespace detail
{
    inline double bits (bool b) { const std::uint64_t u = b ? ~std::uint64_t (0) : 0; double r; std::memcpy (&r, &u, 8); return r; }
    inline std::uint64_t u (double x) { std::uint64_t r; std::memcpy (&r, &x, 8); return r; }
    inline double f (std::uint64_t x) { double r; std::memcpy (&r, &x, 8); return r; }
}
inline F64x2 operator+ (F64x2 a, F64x2 b) { return { a.d[0] + b.d[0], a.d[1] + b.d[1] }; }
inline F64x2 operator- (F64x2 a, F64x2 b) { return { a.d[0] - b.d[0], a.d[1] - b.d[1] }; }
inline F64x2 operator* (F64x2 a, F64x2 b) { return { a.d[0] * b.d[0], a.d[1] * b.d[1] }; }
inline F64x2 operator/ (F64x2 a, F64x2 b) { return { a.d[0] / b.d[0], a.d[1] / b.d[1] }; }
inline F64x2 operator- (F64x2 a) { return { -a.d[0], -a.d[1] }; }
inline F64x2 operator< (F64x2 a, F64x2 b) { return { detail::bits (a.d[0] < b.d[0]), detail::bits (a.d[1] < b.d[1]) }; }
inline F64x2 operator> (F64x2 a, F64x2 b) { return b < a; }
inline F64x2 operator<= (F64x2 a, F64x2 b) { return { detail::bits (a.d[0] <= b.d[0]), detail::bits (a.d[1] <= b.d[1]) }; }
inline F64x2 operator& (F64x2 a, F64x2 b) { using namespace detail; return { f (u (a.d[0]) & u (b.d[0])), f (u (a.d[1]) & u (b.d[1])) }; }
inline F64x2 operator| (F64x2 a, F64x2 b) { using namespace detail; return { f (u (a.d[0]) | u (b.d[0])), f (u (a.d[1]) | u (b.d[1])) }; }
inline F64x2 select (F64x2 m, F64x2 a, F64x2 b) { return { detail::u (m.d[0]) ? a.d[0] : b.d[0], detail::u (m.d[1]) ? a.d[1] : b.d[1] }; }
inline int   maskBits (F64x2 m) { return (detail::u (m.d[0]) ? 1 : 0) | (detail::u (m.d[1]) ? 2 : 0); }
inline F64x2 vmin (F64x2 a, F64x2 b) { return { a.d[0] < b.d[0] ? a.d[0] : b.d[0], a.d[1] < b.d[1] ? a.d[1] : b.d[1] }; }
inline F64x2 vmax (F64x2 a, F64x2 b) { return { a.d[0] > b.d[0] ? a.d[0] : b.d[0], a.d[1] > b.d[1] ? a.d[1] : b.d[1] }; }
inline F64x2 vabs (F64x2 a) { return { std::fabs (a.d[0]), std::fabs (a.d[1]) }; }
inline F64x2 vsqrt (F64x2 a) { return { std::sqrt (a.d[0]), std::sqrt (a.d[1]) }; }
inline F64x2 madd (F64x2 a, F64x2 b, F64x2 c) { return a * b + c; }
inline F64x2 nmadd (F64x2 a, F64x2 b, F64x2 c) { return c - a * b; }
#endif

inline F64x2& operator+= (F64x2& a, F64x2 b) { a = a + b; return a; }
inline F64x2& operator-= (F64x2& a, F64x2 b) { a = a - b; return a; }
inline F64x2& operator*= (F64x2& a, F64x2 b) { a = a * b; return a; }
inline double hmax (F64x2 a) { const double x = a.get (0), y = a.get (1); return x > y ? x : y; }

/** Exponentielle, erreur relative < 1e-14 sur [-700, 700]. */
inline F64x2 vexp (F64x2 x)
{
    x = vmin (vmax (x, F64x2 (-700.0)), F64x2 (700.0));
#if ORION_SSE2
    const F64x2 shift (6755399441055744.0);
    const F64x2 kr = madd (x, F64x2 (1.4426950408889634), shift);
    const F64x2 kd = kr - shift;
    F64x2 r = nmadd (kd, F64x2 (0.6931471803691238), x);
    r = nmadd (kd, F64x2 (1.9082149292705877e-10), r);
    F64x2 p (1.0 / 3628800.0);
    p = madd (p, r, 1.0 / 362880.0); p = madd (p, r, 1.0 / 40320.0); p = madd (p, r, 1.0 / 5040.0);
    p = madd (p, r, 1.0 / 720.0);    p = madd (p, r, 1.0 / 120.0);   p = madd (p, r, 1.0 / 24.0);
    p = madd (p, r, 1.0 / 6.0);      p = madd (p, r, 0.5);           p = madd (p, r, 1.0);  p = madd (p, r, 1.0);
    __m128i e = _mm_sub_epi64 (_mm_castpd_si128 (kr.v), _mm_castpd_si128 (shift.v));
    e = _mm_slli_epi64 (_mm_add_epi64 (e, _mm_set1_epi64x (1023)), 52);
    return _mm_mul_pd (p.v, _mm_castsi128_pd (e));
#else
    return { std::exp (x.d[0]), std::exp (x.d[1]) };
#endif
}

/** Quatre valeurs : deux grandeurs voisines pour deux voies. Registre de 256 bits avec AVX2, sinon deux F64x2 : memes resultats. */
#if ORION_SSE2 && (defined(__FMA__) || defined(__AVX2__)) && !defined(ORION_NO_WIDE)
 #define ORION_WIDE 1
struct F64x4
{
    __m256d v;
    F64x4() {}
    F64x4 (__m256d x) : v (x) {}
    F64x4 (double x) : v (_mm256_set1_pd (x)) {}
    F64x4 (F64x2 a, F64x2 b) : v (_mm256_insertf128_pd (_mm256_castpd128_pd256 (a.v), b.v, 1)) {}
    explicit F64x4 (F64x2 a) : F64x4 (a, a) {}
    static F64x4 load (const F64x2* p) { return _mm256_loadu_pd (reinterpret_cast<const double*> (p)); }
    static F64x4 load (const double* p) { return _mm256_loadu_pd (p); }
    void store (F64x2* p) const { _mm256_storeu_pd (reinterpret_cast<double*> (p), v); }
    F64x4 swapped() const { return _mm256_permute2f128_pd (v, v, 1); }
    F64x2 low() const { return _mm256_castpd256_pd128 (v); } F64x2 high() const { return _mm256_extractf128_pd (v, 1); }
};
inline F64x4 operator+ (F64x4 a, F64x4 b) { return _mm256_add_pd (a.v, b.v); }
inline F64x4 operator- (F64x4 a, F64x4 b) { return _mm256_sub_pd (a.v, b.v); }
inline F64x4 operator* (F64x4 a, F64x4 b) { return _mm256_mul_pd (a.v, b.v); }
inline F64x4 vmin (F64x4 a, F64x4 b) { return _mm256_min_pd (a.v, b.v); }
inline F64x4 vmax (F64x4 a, F64x4 b) { return _mm256_max_pd (a.v, b.v); }
inline F64x4 madd (F64x4 a, F64x4 b, F64x4 c) { return _mm256_fmadd_pd (a.v, b.v, c.v); }
inline F64x4 nmadd (F64x4 a, F64x4 b, F64x4 c) { return _mm256_fnmadd_pd (a.v, b.v, c.v); }
inline F64x4 vexp (F64x4 x)
{
    x = vmin (vmax (x, F64x4 (-700.0)), F64x4 (700.0)); const F64x4 shift (6755399441055744.0), kr = madd (x, F64x4 (1.4426950408889634), shift), kd = kr - shift;
    F64x4 r = nmadd (kd, F64x4 (0.6931471803691238), x); r = nmadd (kd, F64x4 (1.9082149292705877e-10), r); F64x4 p (1.0 / 3628800.0);
    p = madd (p, r, F64x4 (1.0 / 362880.0)); p = madd (p, r, F64x4 (1.0 / 40320.0)); p = madd (p, r, F64x4 (1.0 / 5040.0)); p = madd (p, r, F64x4 (1.0 / 720.0)); p = madd (p, r, F64x4 (1.0 / 120.0)); p = madd (p, r, F64x4 (1.0 / 24.0)); p = madd (p, r, F64x4 (1.0 / 6.0)); p = madd (p, r, F64x4 (0.5)); p = madd (p, r, F64x4 (1.0)); p = madd (p, r, F64x4 (1.0));
    __m256i e = _mm256_sub_epi64 (_mm256_castpd_si256 (kr.v), _mm256_castpd_si256 (shift.v)); e = _mm256_slli_epi64 (_mm256_add_epi64 (e, _mm256_set1_epi64x (1023)), 52); return _mm256_mul_pd (p.v, _mm256_castsi256_pd (e));
}
#else
 #define ORION_WIDE 0
struct F64x4
{
    F64x2 a, b;
    F64x4() {}
    F64x4 (double x) : a (x), b (x) {}
    F64x4 (F64x2 x, F64x2 y) : a (x), b (y) {}
    explicit F64x4 (F64x2 x) : a (x), b (x) {}
    static F64x4 load (const F64x2* p) { return { p[0], p[1] }; }
    static F64x4 load (const double* p) { return { F64x2 (p[0], p[1]), F64x2 (p[2], p[3]) }; }
    void store (F64x2* p) const { p[0] = a; p[1] = b; }
    F64x4 swapped() const { return { b, a }; }
    F64x2 low() const { return a; } F64x2 high() const { return b; }
};
inline F64x4 operator+ (F64x4 a, F64x4 b) { return { a.a + b.a, a.b + b.b }; }
inline F64x4 operator- (F64x4 a, F64x4 b) { return { a.a - b.a, a.b - b.b }; }
inline F64x4 operator* (F64x4 a, F64x4 b) { return { a.a * b.a, a.b * b.b }; }
inline F64x4 vmin (F64x4 a, F64x4 b) { return { vmin (a.a, b.a), vmin (a.b, b.b) }; }
inline F64x4 vmax (F64x4 a, F64x4 b) { return { vmax (a.a, b.a), vmax (a.b, b.b) }; }
inline F64x4 madd (F64x4 a, F64x4 b, F64x4 c) { return { madd (a.a, b.a, c.a), madd (a.b, b.b, c.b) }; }
inline F64x4 nmadd (F64x4 a, F64x4 b, F64x4 c) { return { nmadd (a.a, b.a, c.a), nmadd (a.b, b.b, c.b) }; }
inline F64x4 vexp (F64x4 x) { return { vexp (x.a), vexp (x.b) }; }
#endif
/** y += colonne * s, par paires de lignes. Chaque coefficient de la colonne est ecrit deux fois, une par voie. */
template <int PAIRS> inline void addColumn (F64x4* y, const double* twice, F64x2 s) { const F64x4 k (s); for (int r = 0; r < PAIRS; ++r) y[r] = madd (F64x4::load (twice + 4 * r), k, y[r]); }

/** Met a zero les denormaux pendant la duree de vie de l'objet. */
class ScopedNoDenormals
{
public:
#if ORION_SSE2
    ScopedNoDenormals() : saved (_mm_getcsr()) { _mm_setcsr (saved | 0x8040); }
    ~ScopedNoDenormals() { _mm_setcsr (saved); }
private:
    unsigned int saved;
#endif
};
} // namespace orion
