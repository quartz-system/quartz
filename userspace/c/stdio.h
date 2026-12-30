#pragma once
int puts(const char *s);
#include <stddef.h>
typedef struct quartz_file FILE;
FILE *fopen(const char *, const char *);
int fclose(FILE *);
size_t fread(void *, size_t, size_t, FILE *);
size_t fwrite(const void *, size_t, size_t, FILE *);
int feof(FILE *);
int ferror(FILE *);
#define SEEK_SET 0
#define SEEK_CUR 1
#define SEEK_END 2
#define EOF (-1)
int fseek(FILE *, long, int);
long ftell(FILE *);
void rewind(FILE *);
int fputc(int, FILE *);
int fgetc(FILE *);
char *fgets(char *, int, FILE *);
#include <stdarg.h>
int snprintf(char *, size_t, const char *, ...) __attribute__((format(printf,3,4)));
int vsnprintf(char *, size_t, const char *, va_list);
int printf(const char *, ...) __attribute__((format(printf,1,2)));
int fprintf(FILE *, const char *, ...) __attribute__((format(printf,2,3)));
int sscanf(const char *, const char *, ...) __attribute__((format(scanf,2,3)));
int fscanf(FILE *, const char *, ...) __attribute__((format(scanf,2,3)));
int sprintf(char *, const char *, ...) __attribute__((format(printf,2,3)));
int vfprintf(FILE *, const char *, va_list);
int fflush(FILE *);
#define _IOFBF 0
#define _IOLBF 1
#define _IONBF 2
int setvbuf(FILE *, char *, int, size_t);
int rename(const char *, const char *);
int remove(const char *);
FILE *quartz_stderr(void);
#define stderr (quartz_stderr())
int fileno(FILE *);
