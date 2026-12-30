#pragma once
#include <stddef.h>
int close(int);
int gethostname(char *,size_t);
#include <sys/types.h>
int dup(int);
ssize_t read(int, void *, size_t);
ssize_t write(int, const void *, size_t);
off_t lseek(int, off_t, int);
int unlink(const char *);
#define F_OK 0
#define X_OK 1
#define W_OK 2
#define R_OK 4
int access(const char *, int);
