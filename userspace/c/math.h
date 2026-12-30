#pragma once
#define M_PI 3.14159265358979323846
#define INFINITY (__builtin_inff())
#define NAN (__builtin_nanf(""))
#define HUGE_VAL (__builtin_huge_val())
#define isnan(x) __builtin_isnan(x)
#define isinf(x) __builtin_isinf(x)
#define isfinite(x) __builtin_isfinite(x)
#define signbit(x) __builtin_signbit(x)
double sqrt(double); float sqrtf(float);
double fabs(double); float fabsf(float);
double floor(double); float floorf(float);
double ceil(double); float ceilf(float);
double round(double); float roundf(float);
double rint(double); float rintf(float);
double ldexp(double, int);
double trunc(double); float truncf(float);
double sin(double); float sinf(float);
double cos(double); float cosf(float);
double tan(double); float tanf(float);
double asin(double); float asinf(float);
double acos(double); float acosf(float);
double atan(double); float atanf(float);
double exp(double); float expf(float);
double log(double); float logf(float);
double log10(double); float log10f(float);
double log2(double); float log2f(float);
double atan2(double, double); float atan2f(float, float);
double pow(double, double); float powf(float, float);
double fmod(double, double); float fmodf(float, float);
double hypot(double, double); float hypotf(float, float);
double fmin(double, double); float fminf(float, float);
double fmax(double, double); float fmaxf(float, float);
double copysign(double, double); float copysignf(float, float);
long lrintf(float);
