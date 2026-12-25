/* Four x87 instructions in software, answering as an Intel or as an AMD processor does.
   The README describes them and says how close each model is.

   A number is the ten bytes of an 80-bit extended value, lowest first: what FSTP tbyte stores, and
   the first ten bytes of a `long double` with GCC or Clang on x86.

   Each function returns X87_OK and writes the result, or returns another value and writes nothing. */
#ifndef X87_MODELS_H
#define X87_MODELS_H

#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

enum { X87_OK = 0, X87_NOT_MODELLED = 1, X87_BAD_ARGUMENT = 2 };
enum { X87_INTEL = 0, X87_AMD = 1, X87_ROUNDED = 2 };
enum { X87_NEAREST = 0, X87_DOWN = 1, X87_UP = 2, X87_TOWARD_ZERO = 3 };

/* 2^x - 1, for x from -1 to 1 */
int32_t x87_f2xm1(const void *x, int32_t model, int32_t rounding, void *result);
/* y * log2(x), for x above 0; a NaN for x below 0 */
int32_t x87_fyl2x(const void *y, const void *x, int32_t model, int32_t rounding, void *result);
/* the angle of the point (x, y) in radians */
int32_t x87_fpatan(const void *y, const void *x, int32_t model, int32_t rounding, void *result);
/* the tangent of x radians, for x below 2^63 in size (X87_INTEL: 2^62) */
int32_t x87_fptan(const void *x, int32_t model, int32_t rounding, void *result);

#ifdef __cplusplus
}
#endif
#endif
