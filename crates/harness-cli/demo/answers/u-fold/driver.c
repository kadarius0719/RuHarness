#include <stdio.h>
#include "fold.h"
int main(void) {
  for (int n = -3; n <= 80; n++) printf("case fold(%d) ret=%d\n", n, fold(n));
  return 0;
}
