#include "mix.h"

/* Scrambles one number: times 31, plus 7 (wrapping around, as unsigned). */
int mix(int a) { return (int)((unsigned)a * 31u + 7u); }
