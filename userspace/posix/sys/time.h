#pragma once
#include <stdint.h>
struct timeval { long tv_sec, tv_usec; };
#define FD_SETSIZE 1024
typedef struct { uint64_t bits[16]; } fd_set;
#define FD_ZERO(s) (*(s)=(fd_set){0})
static inline void FD_SET(int fd,fd_set *s) { s->bits[fd/64] |= 1ul << (fd%64); }
static inline int FD_ISSET(int fd,const fd_set *s) { return (s->bits[fd/64] >> (fd%64)) & 1; }
int select(int,fd_set *,fd_set *,fd_set *,struct timeval *);
static inline void FD_CLR(int fd, fd_set *s) { s->bits[fd/64] &= ~(1ul << (fd%64)); }
