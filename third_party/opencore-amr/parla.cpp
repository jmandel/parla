// What Parla calls: decodes frames as they lie in a file, one after the other. Part of Parla, not of opencore-amr.
#include <stdlib.h>
#include "amrnb/interf_dec.h"
#include "amrwb/dec_if.h"

// Bytes of a frame after its first one, by the type of frame. 0 also for types that no recorder writes.
static const int NARROW[16] = {12, 13, 15, 17, 19, 20, 26, 31, 5};
static const int WIDE[16] = {17, 23, 32, 36, 40, 46, 50, 58, 60, 5};

extern "C" {
void *parla_alloc(int bytes) { return malloc(bytes); }

/** Samples in these frames: 160 (narrow band) or 320 (wide band) for each whole one. */
int parla_samples(const unsigned char *in, int bytes, int wide) {
  int frames = 0;
  for (int at = 0; at < bytes; frames++) {
    at += 1 + (wide ? WIDE : NARROW)[in[at] >> 3 & 15];
    if (at > bytes) break;
  }
  return frames * (wide ? 320 : 160);
}

/** Writes that many samples of 16 bits. False if there is no memory. */
int parla_decode(const unsigned char *in, int bytes, int wide, short *out) {
  void *state = wide ? D_IF_init() : Decoder_Interface_init();
  if (!state) return 0;
  for (int at = 0; at < bytes;) {
    const int next = at + 1 + (wide ? WIDE : NARROW)[in[at] >> 3 & 15];
    if (next > bytes) break;
    if (wide) D_IF_decode(state, in + at, out, 0);
    else Decoder_Interface_Decode(state, in + at, out, 0);
    out += wide ? 320 : 160;
    at = next;
  }
  wide ? D_IF_exit(state) : Decoder_Interface_exit(state);
  return 1;
}
}
