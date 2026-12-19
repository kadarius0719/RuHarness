#include "twist.h"

/* Folds a number's higher bits into its lower ones. */
int twist(int a) { return a ^ (a >> 3); }
