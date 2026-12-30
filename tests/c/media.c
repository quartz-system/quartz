#include <quartz.h>
#include <stdio.h>
#include <time.h>
#include <stdlib.h>

static long now(void) {
    struct timespec t;
    if (clock_gettime(CLOCK_MONOTONIC, &t)) return -1;
    return t.tv_sec*1000 + t.tv_nsec/1000000;
}

int main(void) {
    struct quartz_mode mode;
    if (quartz_mode(&mode)) return 5;
    int width = mode.width, height = mode.height;
    unsigned *frame = malloc(width * height * sizeof *frame);
    if (!frame) return 1;
    short samples[480][2];
    for (int i=0;i<480;i++) {
        samples[i][0] = (i%120-60)*18;
        samples[i][1] = -samples[i][0];
    }
    int x=width/2,y=height/2,frames=0,periods=0,keys=0,mouse=0;
    long start=now();
    int captured = 0, done = 0;
    while (mode.interactive || now()-start<1200) {
        struct quartz_event e;
        int r;
        while ((r=quartz_poll(&e))>0) {
            if (e.kind==3 || (e.kind==1 && e.key==1)) { done=1; break; }
            if (e.kind==4) captured=0;
            if (e.kind==1 && e.down && e.key==46) {
                if (quartz_capture(!captured)==0) {
                    captured=!captured;
                    puts(captured ? "captured" : "released");
                }
                continue;
            }
            if (e.kind==1 && e.down) {
                keys++;
                x+=8*((e.key==205)-(e.key==203));
                y+=8*((e.key==208)-(e.key==200));
            }
            if (e.kind==2) { mouse++; x+=e.dx; y+=e.dy; }
            x=(x%width+width)%width; y=(y%height+height)%height;
        }
        if (done) break;
        if (r<0) return 2;
        long elapsed=now()-start;
        if (periods<120 && elapsed>=periods*10) {
            r=quartz_audio(samples);
            if (r<0) return 3;
            periods+=r;
        }
        if (elapsed<frames*40L) continue;
        for (int j=0;j<height;j++) for (int i=0;i<width;i++) {
            unsigned color=0x182049+(j*200/height)*0x010102;
            if (j>height/2-5) {
                int z=25*height/(j-height/2+5);
                color=(((i-width/2)*z/128 ^ (z+(frames%64)*3))&32)?0x413880:0x211d46;
            }
            if ((i==x && j-y<8 && y-j<8)||(j==y && i-x<8 && x-i<8)) color=captured ? 0x61ffac : 0xffce68;
            frame[j*width+i]=color;
        }
        if (quartz_frame(frame,width,height)) return 4;
        if (frames == 0) puts("ready");
        frames++;
    }
    if (captured) quartz_capture(0);
    printf("frames %d periods %d keys %d mouse %d\n",frames,periods,keys,mouse);
    free(frame);
    return !done && (frames<2 || periods<2);
}
