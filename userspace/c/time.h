#pragma once
#define CLOCK_MONOTONIC 1
struct timespec { long tv_sec, tv_nsec; };
int clock_gettime(int, struct timespec *);
typedef long clock_t;
typedef long time_t;
#define CLOCKS_PER_SEC 1000L
clock_t clock(void);
time_t time(time_t *);
char *ctime(const time_t *);
struct tm { int tm_sec, tm_min, tm_hour, tm_mday, tm_mon, tm_year, tm_wday, tm_yday, tm_isdst; };
struct tm *localtime(const time_t *);
char *asctime(const struct tm *);
#include <stddef.h>
struct tm *gmtime(const time_t *);
size_t strftime(char *, size_t, const char *, const struct tm *);
