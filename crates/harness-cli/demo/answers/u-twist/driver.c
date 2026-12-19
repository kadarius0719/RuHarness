#include <stdio.h>
#include "twist.h"
int main(void) {
  for (int a = -300; a <= 300; a++) printf("case twist(%d) ret=%d\n", a, twist(a));
  printf("case twist(2147483647) ret=%d\n", twist(2147483647));
  printf("case twist(-2147483648) ret=%d\n", twist(-2147483647 - 1));
  return 0;
}
