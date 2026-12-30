#include <threads.h>
#include <stdio.h>
#include <stdatomic.h>
#include <stdlib.h>

static mtx_t lock;
static cnd_t ready, go;
static once_flag once = ONCE_FLAG_INIT;
static atomic_int starts;
static int waiting, released, sum, inits, detached;
static thrd_t parent;
#define CHECK(test) do { if (!(test)) return __LINE__; } while (0)

static void init(void) {
    inits++;
    thrd_yield();
    inits++;
}

static int worker(void *arg) {
    int id = *(int *)arg;
    volatile double scale = id + 0.5;
    unsigned old, local;
    __asm__ volatile("stmxcsr %0" : "=m"(old));
    unsigned rounding = (old & ~0x6000u) | ((id & 3) << 13);
    __asm__ volatile("ldmxcsr %0" :: "m"(rounding));
    CHECK(!thrd_equal(parent, thrd_current()));
    CHECK(thrd_join(thrd_current(), NULL) == thrd_error);
    CHECK(mtx_trylock(&lock) == thrd_busy);
    CHECK(mtx_unlock(&lock) == thrd_error);
    atomic_fetch_add(&starts, 1);
    call_once(&once, init);
    CHECK(inits == 2);
    CHECK(mtx_lock(&lock) == 0);
    waiting++;
    cnd_signal(&ready);
    while (!released) CHECK(cnd_wait(&go, &lock) == 0);
    CHECK(mtx_unlock(&lock) == 0);
    for (int n = 0; n < 100; n++) {
        CHECK(mtx_lock(&lock) == 0);
        int saved = sum;
        thrd_yield();
        sum = saved + id;
        CHECK(mtx_unlock(&lock) == 0);
        thrd_yield();
    }
    __asm__ volatile("stmxcsr %0" : "=m"(local));
    CHECK((local & 0x6000) == (rounding & 0x6000));
    CHECK(scale == id + 0.5);
    if (id == 1) thrd_exit(-1);
    return -id;
}

static int finish(void *unused) {
    (void)unused;
    detached++;
    return 0;
}

int main(void) {
    parent = thrd_current();
    CHECK(mtx_init(&lock, mtx_plain) == 0);
    CHECK(cnd_init(&ready) == 0 && cnd_init(&go) == 0);
    thrd_t ids[4];
    int args[] = {1,2,3,4};
    CHECK(mtx_lock(&lock) == 0);
    for (int i=0; i<4; i++) CHECK(thrd_create(&ids[i], worker, &args[i]) == 0);
    thrd_yield();
    CHECK(starts == 4);
    while (waiting != 4) CHECK(cnd_wait(&ready, &lock) == 0);
    released = 1;
    cnd_broadcast(&go);
    CHECK(mtx_unlock(&lock) == 0);
    for (int i=0; i<4; i++) {
        int status;
        CHECK(!thrd_join(ids[i], &status) && status == -args[i]);
        CHECK(thrd_join(ids[i], NULL) == thrd_error);
    }
    CHECK(sum == 1000 && inits == 2);
    mtx_destroy(&lock);
    CHECK(!mtx_init(&lock, mtx_recursive));
    CHECK(!mtx_lock(&lock) && !mtx_trylock(&lock));
    CHECK(cnd_wait(&go, &lock) == thrd_error);
    CHECK(!mtx_unlock(&lock) && !mtx_unlock(&lock));
    for (int i=0; i<80; i++) {
        thrd_t t;
        CHECK(!thrd_create(&t, finish, NULL));
        if (i % 2) thrd_yield();
        CHECK(!thrd_detach(t));
        thrd_yield();
        CHECK(thrd_join(t, NULL) == thrd_error);
    }
    CHECK(detached == 80);
    thrd_t all[40];
    int n=0;
    while (n<40 && !thrd_create(&all[n], finish, NULL)) n++;
    CHECK(n == 40);
    while (n) CHECK(!thrd_join(all[--n], NULL));
    CHECK(!thrd_create(all,finish,NULL) && !thrd_join(all[0],NULL));
    return puts("threads OK") < 0;
}
