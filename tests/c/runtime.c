#include <net/if.h>
#include <errno.h>
#include <strings.h>
#include <stdlib.h>
#include <string.h>
#include <stdio.h>
#include <time.h>

int main(void) {
    struct timespec a, b;
    char date[32], interface[IF_NAMESIZE];
    time_t epoch = 0;
    if (strftime(date, sizeof date, "%a %b %d %H:%M:%S %Y", gmtime(&epoch)) != 24 || strcmp(date, "Thu Jan 01 00:00:00 1970")) return 34;
    if (strftime(date, 4, "%Y", gmtime(&epoch)) || strftime(date, 5, "%Y", gmtime(&epoch)) != 4) return 35;
    if (fileno(stderr) != 2 || !if_indextoname(1, interface) || strcmp(interface, "lo") || if_indextoname(2, interface)) return 36;
    errno = 0;
    if (strtoull("18446744073709551615", 0, 10) != ~0ULL || errno) return 37;
    if (strtoull("18446744073709551616", 0, 10) != ~0ULL || errno != ERANGE) return 38;
    char *end, buf[4] = {0};
    if (strtol(" -0x20!", &end, 0) != -32 || *end != 33 || strtol("010", 0, 0) != 8) return 30;
    errno = 0;
    if (strtol("9223372036854775808!", &end, 10) != 9223372036854775807L || errno != ERANGE || *end != 33) return 31;
    if (strspn("ab1", "ab") != 2 || strcspn("ab1", "1") != 2) return 32;
    if (memccpy(buf, "abc", 98, 3) != buf + 2 || strcmp(buf, "ab")) return 33;
    if (clock_gettime(CLOCK_MONOTONIC, &a)) return 9;
    if (!clock_gettime(99, &a) || calloc((size_t)-1, 2)) return 2;
    char *p = calloc(32, 1);
    if (!p || (size_t)p % 16 || p[31]) return 3;
    strcpy(p, "maps");
    memmove(p+1, p, 5);
    if (strcmp(p, "mmaps") || strchr(p, 's') != p+4) return 4;
    memmove(p, p+1, 5);
    if (strcasecmp("Map", "mAP") || strncasecmp("ABC1", "abc2", 3) || strcasecmp("A", "ab") >= 0) return 5;
    if (strncmp(p, "map1", 3) || strlen(p) != 4) return 5;
    if (realloc(p, (size_t)-1) || memcmp(p, "maps", 4)) return 6;
    char *q = realloc(p, 6000);
    if (!q || strcmp(q, "maps")) return 7;
    free(q);
    // Adjacent freed blocks must satisfy a larger request together.
    char *left = malloc(2000), *right = malloc(2000);
    if (!left || !right) return 15;
    size_t first = (size_t)left;
    free(left);
    free(right);
    p = malloc(6000);
    if (!p || (size_t)p != first || fopen("../input", "r") || fopen("input", "w")) return 8;
    FILE *in = fopen("input", "rb");
    FILE *out = fopen("save", "wb");
    if (!in || !out || fopen("input", "r")) return 10;
    if (fread(p, 2, 3000, in) != 2500 || !feof(in) || ferror(in)) return 11;
    if (ftell(in) != 5000 || fseek(in, 0, SEEK_SET) || fgetc(in) != p[0] || fclose(in)) return 18;
    if (p[4999] != 'z') return 12;
    if (p[0] == '?') {
        if (fwrite(p, 1, 5000, out) != 5000) return 16;
        if (fwrite(p, 1, 5000, out) == 5000 || !ferror(out) || !fclose(out)) return 17;
        free(p);
        return 0;
    }
    int fail = p[0] == '!';
    memcpy(p, "map", 3);
    memset(p+3, '.', 2);
    if (fputc(0x16d, out) != 'm' || fprintf(out, "%s", "ap..") != 4 || fwrite(p+5, 1, 4995, out) != 4995 || ftell(out) != 5000 || ferror(out) || fclose(out)) return 13;
    free(p);
    if (clock_gettime(CLOCK_MONOTONIC, &b) || b.tv_nsec >= 1000000000 ||
        b.tv_sec < a.tv_sec || (b.tv_sec == a.tv_sec && b.tv_nsec < a.tv_nsec)) return 14;
    return fail ? 7 : 0;
}
