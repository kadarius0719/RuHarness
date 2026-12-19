#include <stdio.h>
#include "fold.h"
#include "twist.h"

/* Run as `demo -c FILE`: counts the bytes of FILE and prints two numbers
   made from that count. Ends with 2 when there is no FILE to read. */
int main(int argc, char** argv) {
  int count = 0, c;
  FILE* f = argc > 2 ? fopen(argv[2], "rb") : NULL;
  if (!f) return 2;
  while ((c = fgetc(f)) != EOF) count++;
  fclose(f);
  printf("%d %d\n", fold(count % 50), twist(count));
  return 0;
}
