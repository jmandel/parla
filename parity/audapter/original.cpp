// Runs the formant tracker of Audapter by itself: original FILE.wav ORDER LIFTER F1 F2 > FILE.txt
// The file has 16-bit samples of one channel at 12 kHz. See README.md for how to build it.
//
// Each line: the time in the middle of a snapshot, and unless it is silent or a fricative, the four formants that were
// chosen and their mean over the last eight snapshots, in Hz.
#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <limits>
#include <vector>
#include "mex.h"
#define private public
#include "lpc_formant.h"
#undef private

int main(int, char **v) {
  // As in Audapter.cpp with the settings of getDefaultParams.m.
  const int STEP = 16, DELAY = 7, WINDOW = STEP + 2 * (DELAY - 1) * STEP, MIDDLE = (DELAY - 1) * STEP, RATE = 12000;
  FILE *f = fopen(v[1], "rb");
  fseek(f, 44, SEEK_SET);
  std::vector<double> x, y;
  int16_t s;
  double peak = 0;
  while (fread(&s, 2, 1, f) == 1) x.push_back(s / 32768.0), peak = std::max(peak, std::fabs(x.back()));
  for (double &a : x) a *= 0.9 / peak;
  for (size_t i = 0; i < x.size(); i++) y.push_back(x[i] - (i ? 0.98 * x[i - 1] : 0));

  LPFormantTracker t(atoi(v[2]), RATE, WINDOW, 1024, atoi(v[3]), 4, 1, 0.8, 1, atof(v[4]), atof(v[5]), true, 8,
                     CepstralPitchTrackerConfig());
  for (int i = 0; i < 20; i++) t.phi_us[i] = 0;  // The original leaves these as they are in memory.
  double level = 0, high = 0, radius[32] = {}, phi[32] = {}, bandwidth[32] = {}, formants[8];
  for (size_t start = 0; start + WINDOW <= x.size(); start += STEP) {
    double a = 0, b = 0;
    for (size_t i = start + MIDDLE; i < start + MIDDLE + STEP; i++) a += x[i] * x[i], b += y[i] * y[i];
    a = sqrt(a / STEP), b = sqrt(b / STEP);
    level = 0.1 * a + 0.9 * level, high = 0.1 * b + 0.9 * high;
    printf("%.10g", (start + WINDOW / 2.0) / RATE);
    if (level >= 0.02 && level / high >= (level >= 0.04 ? 1.3 / 1.3 : 1.3)) {
      t.procFrame(&y[start], a, radius, phi, bandwidth, formants);
      for (int k = 0; k < 4; k++) printf(" %.12g", t.phi_us[k] * RATE / (2 * M_PI));
      for (int k = 0; k < 4; k++) printf(" %.12g", formants[k]);
    } else {
      t.postSupraThreshReset();
      for (int k = 0; k < 4; k++) radius[k] = 0;
    }
    puts("");
  }
}
