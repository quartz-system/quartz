#pragma once
// Revision 1. Display returns zero on success. Poll and audio return
// one on delivery, zero if empty/busy. All three return -1 on error.
struct quartz_event {
    unsigned char kind, key, down, buttons; // 1 key, 2 mouse, 3 close, 4 focus lost, 5 resized (dx, dy = width, height)
    short dx, dy;
};
int quartz_present(const unsigned pixels[200][320]); // XRGB8888
int quartz_poll(struct quartz_event *);
int quartz_audio(const short samples[480][2]); // 48 kHz signed stereo

struct quartz_mode { unsigned short width, height; unsigned interactive; };
int quartz_mode(struct quartz_mode *);
int quartz_frame(const unsigned *pixels, unsigned short width, unsigned short height);
int quartz_capture(int enabled); // 0 on success, -1 if unavailable
int quartz_has_audio(void); // playback grant present
