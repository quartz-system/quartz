#pragma once
#define EXIT_SUCCESS 0
#define EXIT_FAILURE 1
#include <stddef.h>
void *malloc(size_t);
void *calloc(size_t, size_t);
void *realloc(void *, size_t);
void free(void *);
double atof(const char *);
double strtod(const char *, char **);
float strtof(const char *, char **);
int atoi(const char *);
int abs(int);
#define RAND_MAX 2147483647
void srand(unsigned);
int rand(void);
_Noreturn void exit(int);
void qsort(void *, size_t, size_t, int (*)(const void *, const void *));
long labs(long);
char *getenv(const char *);
long strtol(const char *, char **, int);
unsigned long long strtoull(const char *, char **, int);
