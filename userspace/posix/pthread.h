#pragma once
#include <threads.h>
#include <stddef.h>
#include <errno.h>

typedef thrd_t pthread_t;
typedef mtx_t pthread_mutex_t;
typedef cnd_t pthread_cond_t;
typedef once_flag pthread_once_t;
typedef struct pthread_attr pthread_attr_t;
typedef struct pthread_mutexattr pthread_mutexattr_t;
typedef struct pthread_condattr pthread_condattr_t;
#define PTHREAD_MUTEX_INITIALIZER {0,0,0}
#define PTHREAD_COND_INITIALIZER {0}
#define PTHREAD_ONCE_INIT ONCE_FLAG_INIT

int pthread_create(pthread_t *, const pthread_attr_t *, void *(*)(void *), void *);
_Noreturn void pthread_exit(void *);
int pthread_join(pthread_t, void **);
static inline pthread_t pthread_self(void) { return thrd_current(); }
static inline int pthread_equal(pthread_t a, pthread_t b) { return thrd_equal(a, b); }
static inline int pthread_detach(pthread_t t) { return thrd_detach(t) ? EINVAL : 0; }
static inline int pthread_once(pthread_once_t *flag, void (*init)(void)) {
    call_once(flag, init);
    return 0;
}
static inline int pthread_mutex_init(pthread_mutex_t *m, const pthread_mutexattr_t *a) {
    return a ? EINVAL : mtx_init(m, mtx_plain);
}
static inline int pthread_mutex_lock(pthread_mutex_t *m) { return mtx_lock(m) ? EDEADLK : 0; }
static inline int pthread_mutex_trylock(pthread_mutex_t *m) { return mtx_trylock(m) ? EBUSY : 0; }
static inline int pthread_mutex_unlock(pthread_mutex_t *m) { return mtx_unlock(m); }
static inline int pthread_mutex_destroy(pthread_mutex_t *m) { mtx_destroy(m); return 0; }
static inline int pthread_cond_init(pthread_cond_t *c, const pthread_condattr_t *a) {
    return a ? EINVAL : cnd_init(c);
}
static inline int pthread_cond_wait(pthread_cond_t *c, pthread_mutex_t *m) { return cnd_wait(c,m); }
static inline int pthread_cond_signal(pthread_cond_t *c) { return cnd_signal(c); }
static inline int pthread_cond_broadcast(pthread_cond_t *c) { return cnd_broadcast(c); }
static inline int pthread_cond_destroy(pthread_cond_t *c) { cnd_destroy(c); return 0; }
