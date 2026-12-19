#include "fold.h"
#include "mix.h"

/* Adds up mix(i) ^ i for every i from 0 to n - 1; keeps the last 5 digits. */
int fold(int n) {
  unsigned s = 0;
  for (int i = 0; i < n; i++) s += (unsigned)mix(i) ^ (unsigned)i;
  return (int)(s % 100000u);
}
