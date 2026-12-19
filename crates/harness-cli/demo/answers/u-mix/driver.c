#include <stdio.h>
#include "mix.h"
int main(void) {
  for (int a = -300; a <= 300; a++) printf("case mix(%d) ret=%d\n", a, mix(a));
  printf("case mix(2147483647) ret=%d\n", mix(2147483647));
  return 0;
}
