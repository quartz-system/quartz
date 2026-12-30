#include <math.h>
#include <stdlib.h>
#include <stdio.h>
#include <string.h>

static int near(double a, double b) { return fabs(a-b) < 1e-10; }

int main(void) {
    volatile double angle = M_PI / 6;
    double x = cos(angle), y = sin(angle);
    if (!near(y, 0.5) || !near(x*x+y*y, 1) || !near(atan2(y,x),angle)) return 1;
    if (!near(acos(x), angle) || !near(asin(y), angle) || !near(atan(tan(angle)), angle)) return 2;
    if (!near(sqrt(25), 5) || !near(hypot(3,4), 5) || !near(pow(2,10), 1024)) return 3;
    if (!near(log(exp(2)), 2) || !near(log10(100),2) || !near(log2(8),3)) return 4;
    if (ceil(-1.1)!=-1 || floor(-1.1)!=-2 || trunc(-1.1)!=-1 || round(-1.5)!=-2 || fmod(-5,2)!=-1) return 5;
    float s = sinf(angle), c = cosf(angle);
    if (fabsf(s*s+c*c-1)>1e-5f || sqrtf(16)!=4 || fabsf(atan2f(s,c)-angle)>1e-5f) return 6;
    if (!isnan(sqrt(-1)) || !isinf(log(0)) || !signbit(copysign(0,-1)) || fmin(NAN,3)!=3 || fmax(3,4)!=4) return 7;

    char buf[128];
    snprintf(buf, sizeof buf, "%+.2f %08.3f %.0f %.0f %.2e", y,-0.0,2.5,3.5,0.001);
    if (strcmp(buf, "+0.50 -000.000 2 4 1.00e-03")) return 8;
    snprintf(buf, sizeof buf, "%.3g %.3G %.4g %.1E %f %F", 999.9,0.00001234,1.25,1e100,INFINITY,NAN);
    if (strcmp(buf, "1e+03 1.23E-05 1.25 1.0E+100 inf NAN")) return 9;
    if (snprintf(buf, 5, "%.*f", 5, -2.25)!=8 || strcmp(buf, "-2.2")) return 10;
    if (snprintf(NULL, 0, "%.6f", 1e308)!=316) return 11;
    snprintf(buf, sizeof buf, "%.0f%.0f%.0f%.0f%.0f%.0f%.0f%.0f%.0f",1.,2.,3.,4.,5.,6.,7.,8.,9.);
    if (strcmp(buf,"123456789")) return 12;
    float speed;
    double scale;
    char label[8], *end;
    if (sscanf("3.2e2fps -.125", "%f%7s %lf", &speed, label, &scale) != 3 ||
        speed != 320 || strcmp(label,"fps") || scale != -0.125) return 13;
    if (strtod("  -1.75e+2ms", &end) != -175 || strcmp(end,"ms")) return 14;
    if (strtof("1e-", &end) != 1 || strcmp(end,"e-") || atof(" .5") != .5) return 15;
    return printf("yaw %d: %.3f %.3f\n", 30, x, y)<0;
}
