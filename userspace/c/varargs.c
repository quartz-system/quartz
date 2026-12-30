// Only the C compiler needs to know how va_list is represented.
#include <stdio.h>
extern int q_print(FILE *, char *, size_t, const char *, va_list *);
extern int q_scan(FILE *, const char *, const char *, va_list *);

__attribute__((visibility("hidden")))
unsigned long q_next(va_list *ap, int kind) {
    switch (kind) {
    case 'f': { union { double d; unsigned long bits; } v = { va_arg(*ap, double) }; return v.bits; }
    case 'F': return (unsigned long)va_arg(*ap, float *);
    case 'G': return (unsigned long)va_arg(*ap, double *);
    case 'd': return va_arg(*ap, int);
    case 'u': return va_arg(*ap, unsigned);
    case 'l': return va_arg(*ap, long);
    case 'z': return va_arg(*ap, unsigned long);
    case 'D': return (unsigned long)va_arg(*ap, int *);
    case 'U': return (unsigned long)va_arg(*ap, unsigned *);
    case 'L': return (unsigned long)va_arg(*ap, long *);
    case 'Z': return (unsigned long)va_arg(*ap, unsigned long *);
    default: return (unsigned long)va_arg(*ap, char *);
    }
}

int vsnprintf(char *s, size_t n, const char *fmt, va_list args) {
    va_list ap;
    va_copy(ap, args);
    int result = q_print(NULL, s, n, fmt, &ap);
    va_end(ap);
    return result;
}

#define FORWARD(call) do { va_list ap; va_start(ap, fmt); \
    int result = (call); va_end(ap); return result; } while (0)

int snprintf(char *s, size_t n, const char *fmt, ...) {
    FORWARD(q_print(NULL, s, n, fmt, &ap));
}
int printf(const char *fmt, ...) {
    FORWARD(q_print(NULL, NULL, (size_t)-1, fmt, &ap));
}
int fprintf(FILE *f, const char *fmt, ...) {
    FORWARD(q_print(f, NULL, 0, fmt, &ap));
}
int sscanf(const char *s, const char *fmt, ...) {
    FORWARD(q_scan(NULL, s, fmt, &ap));
}
int fscanf(FILE *f, const char *fmt, ...) {
    FORWARD(q_scan(f, NULL, fmt, &ap));
}
int sprintf(char *s, const char *fmt, ...) {
    FORWARD(q_print(NULL, s, (size_t)-1, fmt, &ap));
}
int vfprintf(FILE *f, const char *fmt, va_list args) {
    va_list ap;
    va_copy(ap, args);
    int result = q_print(f, NULL, 0, fmt, &ap);
    va_end(ap);
    return result;
}

extern int quartz_nonblock(int, unsigned long, const int *);
int ioctl(int fd, unsigned long op, ...) {
    if (op != 0x5421) return quartz_nonblock(fd, op, NULL);
    va_list ap;
    va_start(ap, op);
    int *value = va_arg(ap, int *);
    va_end(ap);
    return quartz_nonblock(fd, op, value);
}
