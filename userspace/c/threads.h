#pragma once
typedef unsigned long thrd_t;
typedef int (*thrd_start_t)(void *);
typedef struct { thrd_t owner; unsigned depth, recursive; } mtx_t;
typedef struct { unsigned char token; } cnd_t;
typedef unsigned long once_flag;
#define ONCE_FLAG_INIT 0
enum { thrd_success, thrd_error, thrd_busy, thrd_nomem };
enum { mtx_plain, mtx_recursive };
thrd_t thrd_current(void);
static inline int thrd_equal(thrd_t a, thrd_t b) { return a == b; }
int thrd_create(thrd_t *, thrd_start_t, void *);
int thrd_join(thrd_t, int *);
int thrd_detach(thrd_t);
void thrd_yield(void);
_Noreturn void thrd_exit(int);
int mtx_init(mtx_t *, int);
int mtx_lock(mtx_t *);
int mtx_trylock(mtx_t *);
int mtx_unlock(mtx_t *);
static inline void mtx_destroy(mtx_t *m) { (void)m; }
static inline int cnd_init(cnd_t *c) { c->token = 0; return thrd_success; }
static inline void cnd_destroy(cnd_t *c) { (void)c; }
int cnd_wait(cnd_t *, mtx_t *);
int cnd_signal(cnd_t *);
int cnd_broadcast(cnd_t *);
void call_once(once_flag *, void (*)(void));
