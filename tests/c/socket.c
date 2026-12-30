#include <arpa/inet.h>
#include <netdb.h>
#include <net/if.h>
#include <errno.h>
#include <ifaddrs.h>
#include <threads.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/ioctl.h>
#include <sys/time.h>
#include <sys/stat.h>
#include <unistd.h>
#include <time.h>

#define CHECK(e) do { if (!(e)) return __LINE__; } while (0)

static int sender(void *arg) {
    CHECK(close(-1)==-1 && errno==EBADF);
    CHECK(send(*(int *)arg,"T",1,0)==1);
    return 0;
}

static int test(int family, const char *ip) {
    struct addrinfo hints = {.ai_family=family, .ai_socktype=SOCK_DGRAM}, *addr;
    CHECK(!getaddrinfo(ip, "27960", &hints, &addr));
    char text[46], service[6];
    CHECK(!getnameinfo(addr->ai_addr, addr->ai_addrlen, text, sizeof text, service, sizeof service, NI_NUMERICHOST));
    CHECK(!strcmp(text, ip) && !strcmp(service,"27960"));
    int a = socket(family, SOCK_DGRAM, 0), b = socket(family, SOCK_DGRAM, IPPROTO_UDP);
    CHECK(a >= 3 && b > a);
    int on = 1;
    CHECK(!ioctl(a, FIONBIO, &on));
    CHECK(!setsockopt(a, SOL_SOCKET, SO_BROADCAST, &on, sizeof on));
    CHECK(!bind(a,addr->ai_addr,addr->ai_addrlen));
    CHECK(bind(b,addr->ai_addr,addr->ai_addrlen)==-1 && errno==EADDRINUSE);
    CHECK(recv(a,text,sizeof text,0)==-1 && errno==EAGAIN);
    CHECK(!connect(b,addr->ai_addr,addr->ai_addrlen));
    CHECK(send(b,"hello",5,0)==5 && send(b,"!",1,0)==1);
    fd_set rd;
    FD_ZERO(&rd);
    FD_SET(a,&rd);
    struct timeval now = {0};
    CHECK(select(b+1,&rd,NULL,NULL,&now)==1 && FD_ISSET(a,&rd));
    struct sockaddr_storage src;
    socklen_t n=sizeof src;
    CHECK(recvfrom(a,text,3,0,(struct sockaddr *)&src,&n)==3 && !memcmp(text,"hel",3));
    CHECK(n==addr->ai_addrlen && src.ss_family==family);
    CHECK(recv(a,text,1,0)==1 && *text=='!');
    CHECK(select(b+1,&rd,NULL,NULL,&now)==0 && !FD_ISSET(a,&rd));
    CHECK(sendto(a,"ok",2,0,(struct sockaddr *)&src,n)==2);
    CHECK(recv(b,text,2,0)==2 && !memcmp(text,"ok",2));
    thrd_t thread;
    int result;
    errno=EAGAIN;
    CHECK(!thrd_create(&thread,sender,&b));
    FD_SET(a,&rd);
    CHECK(select(b+1,&rd,NULL,NULL,NULL)==1 && FD_ISSET(a,&rd));
    CHECK(!thrd_join(thread,&result) && !result && errno==EAGAIN);
    CHECK(recv(a,text,1,0)==1 && text[0]=='T');
    static char payload[65000];
    CHECK(send(b,payload,65508,0)==-1 && errno==EMSGSIZE);
    for (int i=0;i<4;i++) CHECK(send(b,payload,sizeof payload,0)==sizeof payload);
    CHECK(send(b,payload,sizeof payload,0)==-1 && errno==EAGAIN);
    CHECK(recv(a,text,1,0)==1 && send(b,payload,sizeof payload,0)==sizeof payload);
    CHECK(!close(a) && !close(b));
    CHECK(socket(family,SOCK_DGRAM,0)==a);
    CHECK(!ioctl(a,FIONBIO,&on) && recv(a,text,1,0)==-1 && errno==EAGAIN);
    CHECK(!close(a));
    CHECK(close(b)==-1 && errno==EBADF);
    freeaddrinfo(addr);
    return 0;
}
int main(void) {
    int status=test(AF_INET,"127.0.0.1");
    if (status) return status;
    status=test(AF_INET6,"::1");
    if (status) return status;
    struct sockaddr_in remote={.sin_family=AF_INET,.sin_port=htons(53)};
    CHECK(inet_pton(AF_INET,"192.0.2.1",&remote.sin_addr)==1);
    int fd=socket(AF_INET,SOCK_DGRAM,0);
    CHECK(connect(fd,(struct sockaddr *)&remote,sizeof remote)==-1 && errno==ENETUNREACH);
    CHECK(!close(fd) && if_nametoindex("lo")==1);
    CHECK(gethostbyname("localhost")->h_length==4);
    struct ifaddrs *ifs;
    CHECK(!getifaddrs(&ifs) && ifs && !strcmp(ifs->ifa_name,"lo"));
    CHECK(ifs->ifa_addr->sa_family==AF_INET && ifs->ifa_next->ifa_addr->sa_family==AF_INET6);
    freeifaddrs(ifs);
    CHECK(socket(AF_INET,SOCK_STREAM,0)==-1 && errno==EPROTONOSUPPORT);
    CHECK(!getenv("HOME"));
    CHECK(umask(077)==022 && umask(022)==077);
    time_t epoch=951782400;
    CHECK(!strcmp(asctime(localtime(&epoch)),"Tue Feb 29 00:00:00 2000\n"));
    struct timeval pause = {0,2000};
    struct timespec start,end;
    if (clock_gettime(CLOCK_MONOTONIC,&start)==0) {
        CHECK(!select(0,NULL,NULL,NULL,&pause));
        CHECK(!clock_gettime(CLOCK_MONOTONIC,&end));
        CHECK((end.tv_sec-start.tv_sec)*1000000000L+end.tv_nsec-start.tv_nsec>=2000000);
    } else {
        CHECK(select(0,NULL,NULL,NULL,&pause)==-1 && errno==EPERM);
    }
    CHECK(fprintf(stderr,"socket OK\n")==10);
    return 0;
}
