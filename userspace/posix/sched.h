#pragma once
#include <threads.h>
static inline int sched_yield(void) { thrd_yield(); return 0; }
