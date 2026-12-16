#include <stdio.h>
__attribute__((constructor)) static void ruharness_stdout_by_line(void) {
    setvbuf(stdout, NULL, _IOLBF, 0);
}
