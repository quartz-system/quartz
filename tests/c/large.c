#include <stdio.h>
#include <stdlib.h>

#define M (1024u * 1024)
static volatile unsigned char data[32 * M];

static int touch(volatile unsigned char *p, unsigned size) {
    for (unsigned i = 0; i < size; i += 4096) {
        if (p[i]) return 0;
        p[i] = 1 + (i / 4096) % 251;
    }
    p[size - 1] = 37;
    return 1;
}

int main(void) {
    if (!touch(data, sizeof data)) return 1;
    volatile unsigned char *guard = malloc(4096);
    if (!guard) return 2;
    *guard = 73;
    unsigned char *a = malloc(128 * M);
    if (!a) {
        if (!malloc(4 * M) || *guard != 73 || data[sizeof data - 1] != 37) return 3;
        puts("recovered");
        return 0;
    }
    unsigned char *b = malloc(48 * M);
    if (!b || !touch(a, 128 * M) || !touch(b, 48 * M)) return 4;
    if (*guard != 73 || a[128 * M - 1] != 37 || data[sizeof data - 1] != 37) return 5;
    puts("large OK");
    return 0;
}
