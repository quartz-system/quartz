#include <pthread.h>
#include <sched.h>
#include <stdio.h>

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t ready = PTHREAD_COND_INITIALIZER;
static pthread_once_t once = PTHREAD_ONCE_INIT;
static int frame, initialized;
static void init(void) { initialized++; }

static void *render(void *arg) {
    pthread_once(&once, init);
    pthread_mutex_lock(&lock);
    while (!frame) pthread_cond_wait(&ready, &lock);
    *(int *)arg = frame * 2;
    pthread_mutex_unlock(&lock);
    pthread_exit(arg);
}

static void *dispatch(void *arg) {
    pthread_t child;
    void *result;
    if (pthread_create(&child, NULL, render, arg)) return NULL;
    sched_yield();
    if (pthread_join(child, &result)) return NULL;
    return result;
}

int main(void) {
    if (pthread_join(pthread_self(), NULL) != EDEADLK) return 3;
    if (pthread_mutex_lock(&lock) || pthread_mutex_trylock(&lock) != EBUSY ||
        pthread_mutex_unlock(&lock)) return 4;
    pthread_t worker;
    int pixels = 0;
    void *result;
    pthread_once(&once, init);
    if (pthread_create(&worker, NULL, dispatch, &pixels)) return 1;
    sched_yield();
    pthread_mutex_lock(&lock);
    frame = 320;
    pthread_cond_signal(&ready);
    pthread_mutex_unlock(&lock);
    if (pthread_join(worker, &result) || result != &pixels || pixels != 640 || initialized != 1)
        return 2;
    return printf("pthread OK\n") != 11;
}
