#include <assert.h>
#include <time.h>
#include <ctype.h>
#include <limits.h>
#include <math.h>
#include <setjmp.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static int compare(const void *a, const void *b) {
    return *(const int *)a - *(const int *)b;
}
int (*absolute)(int) = abs;
static jmp_buf recover;
static void jump(int n) { longjmp(recover, n); }

int main(void) {
    char ports[32];
    snprintf(ports, sizeof ports, "%hu %hd %hhu %hhd", 26000, -12, 257, 255);
    assert(!strcmp(ports, "26000 -12 1 -1"));
    int a[]={5,3,3,9,0,2,-1};
    qsort(a,7,sizeof(int),compare);
    for (int i=1;i<7;i++) if(a[i-1]>a[i]) return 1;
    char buf[32];
    memset(buf,'?',sizeof buf);
    strncpy(buf,"one",6);
    if(buf[5]!=0 || buf[6]!='?') return 2;
    strncat(buf,".two!",4);
    strcat(buf,".");
    if (strstr(buf,"two")!=buf+4 || strpbrk(buf,"a.")!=buf+3 ||
        strrchr(buf,'.')!=buf+7 || strrchr(buf,0)!=buf+8) return 3;
    if (atoi(" -2147483648!")!=INT_MIN || labs(-12)!=12 || absolute(-4)!=4 ||
        lrintf(2.5f)!=2 || lrintf(-3.5f)!=-4) return 4;
    if (!isspace('\r') || isalpha(EOF) || !isxdigit('B') || tolower('Z')!='z') return 5;
    srand(19);
    int n=rand();
    srand(19);
    if (n!=rand() || rand()==n) return 6;
    switch (setjmp(recover)) {
        case 0: jump(0); break;
        case 1: jump(17); break;
        case 17: break;
        default: return 7;
    }
    if (sprintf(buf,"%s %d","ok",19)!=5 || strcmp(buf,"ok 19")) return 8;
    time_t t=951782400;
    if (strcmp(ctime(&t),"Tue Feb 29 00:00:00 2000\n")) return 9;
    t=4107542400L;
    if (strcmp(ctime(&t),"Mon Mar  1 00:00:00 2100\n")) return 10;
    if (time(&t)==-1) {
        if (clock()!=-1) return 11;
    } else {
        if (t<951782400 || t>951782410 || clock()<0) return 12;
        puts("clocks OK");
    }
    puts("standard OK");
    exit(0);
}
