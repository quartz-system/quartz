#pragma once
#include <sys/types.h>
mode_t umask(mode_t);
int mkdir(const char *, mode_t);
struct stat { mode_t st_mode; off_t st_size; };
#define S_IFMT 0170000
#define S_IFDIR 0040000
#define S_IFREG 0100000
#define S_ISDIR(m) (((m) & S_IFMT) == S_IFDIR)
#define S_ISREG(m) (((m) & S_IFMT) == S_IFREG)
int stat(const char *, struct stat *);
