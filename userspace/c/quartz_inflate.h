#pragma once
// Raw DEFLATE. Use separate, non-overlapping buffers. Counts return unused
// bytes. Result 0 means continue, 1 means complete, negative means error.
void *quartz_inflate_open(void);
void quartz_inflate_reset(void *state);
void quartz_inflate_close(void *state);
int quartz_inflate(void *state, const unsigned char *input, unsigned *available,
                   unsigned char *output, unsigned *space);
