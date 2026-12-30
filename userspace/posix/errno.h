#pragma once
// Error numbers returned directly by pthread operations.
#define EPERM 1
#define EAGAIN 11
#define EBUSY 16
#define EINVAL 22
#define EDEADLK 35
#define EBADF 9
#define ENOMEM 12
#define EWOULDBLOCK EAGAIN
#define EAFNOSUPPORT 97
#define EADDRINUSE 98
#define EADDRNOTAVAIL 99
#define ECONNRESET 104
int *quartz_errno(void);
#define errno (*quartz_errno())
#define ENETUNREACH 101
#define ENOSPC 28
#define EMSGSIZE 90
#define EPROTONOSUPPORT 93
#define ENOPROTOOPT 92
#define EMFILE 24
#define EDESTADDRREQ 89
#define ENODEV 19
#define ENAMETOOLONG 36
#define EFAULT 14
#define ERANGE 34
#define ECONNREFUSED 111
#define ENOENT 2
#define EIO 5
#define EACCES 13
#define ENOTSUP 95
