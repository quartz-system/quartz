#include <threads.h>
int main(void) {
    mtx_t lock;
    cnd_t event;
    mtx_init(&lock, mtx_plain);
    cnd_init(&event);
    mtx_lock(&lock);
    cnd_wait(&event, &lock);
    return 1;
}
