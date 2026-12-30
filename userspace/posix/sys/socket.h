#pragma once
#include <sys/types.h>
typedef unsigned socklen_t;
typedef unsigned short sa_family_t;
struct sockaddr { sa_family_t sa_family; char sa_data[14]; };
struct sockaddr_storage { sa_family_t ss_family; char pad[118]; unsigned long align; };
#define AF_UNSPEC 0
#define AF_INET 2
#define AF_INET6 10
#define SOCK_STREAM 1
#define SOCK_DGRAM 2
#define SOL_SOCKET 1
#define SO_BROADCAST 6
int socket(int,int,int);
int bind(int,const struct sockaddr *,socklen_t);
int connect(int,const struct sockaddr *,socklen_t);
int getsockname(int,struct sockaddr *,socklen_t *);
int setsockopt(int,int,int,const void *,socklen_t);
ssize_t send(int,const void *,size_t,int);
ssize_t recv(int,void *,size_t,int);
ssize_t sendto(int,const void *,size_t,int,const struct sockaddr *,socklen_t);
ssize_t recvfrom(int,void *,size_t,int,struct sockaddr *,socklen_t *);

#define PF_INET AF_INET
#define PF_INET6 AF_INET6
