/* Things a run may not do, each asked for in a form that does no harm where
 * it is let through (tests/own_tests.rs runs this outside the confinement too).
 *
 *   asks                   prints the priority of the process that started it
 *   asks <pid> <priority>  gives that process the priority it ALREADY has, and
 *                          asks the disk for a file name nobody has, for a
 *                          thousandth of a second (searchfs), and holds a
 *                          shared lock on a system file nobody locks, let go
 *                          at once
 *   asks program <file>    opens the file for reading only and asks, by the name
 *                          of the number it is open under (`/dev/fd/<n>`), for
 *                          the mode and the times it ALREADY has
 */
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/attr.h>
#include <sys/file.h>
#include <sys/resource.h>
#include <sys/stat.h>
#include <unistd.h>

struct name {
  u_int32_t size;
  attrreference_t at;
  char text[64];
};

static int search(void) {
  struct name from = {0}, to = {0};
  struct attrlist back = {0};
  struct fssearchblock b = {0};
  struct searchstate state;
  unsigned long found = 0;
  char out[4096];
  memset(&state, 0, sizeof state);
  strcpy(from.text, "no-such-name-at-all-7c1");
  from.at.attr_dataoffset = sizeof from.at;
  from.at.attr_length = (u_int32_t)strlen(from.text) + 1;
  from.size = sizeof from;
  to.size = sizeof to;
  back.bitmapcount = b.searchattrs.bitmapcount = ATTR_BIT_MAP_COUNT;
  back.commonattr = b.searchattrs.commonattr = ATTR_CMN_NAME;
  b.returnattrs = &back;
  b.returnbuffer = out;
  b.returnbuffersize = sizeof out;
  b.maxmatches = 1;
  b.timelimit.tv_usec = 1000;
  b.searchparams1 = &from;
  b.sizeofsearchparams1 = sizeof from;
  b.searchparams2 = &to;
  b.sizeofsearchparams2 = sizeof to;
  errno = 0;
  if (searchfs("/System/Volumes/Data", &b, &found, 0x08000103,
               SRCHFS_START | SRCHFS_MATCHFILES, &state) == 0)
    return 0;
  /* EAGAIN: it was searching when its time was up. */
  return errno == EAGAIN || errno == EBUSY ? 0 : errno;
}

static int lock(void) {
  int f = open("/usr/share/zoneinfo/UTC", O_RDONLY);
  errno = 0;
  if (flock(f, LOCK_SH | LOCK_NB) != 0) return errno;
  flock(f, LOCK_UN);
  return 0;
}

static int by_number(const char *path) {
  char name[32];
  struct stat s;
  int f = open(path, O_RDONLY);
  if (f < 0 || fstat(f, &s) != 0) return 1;
  const struct timespec same[2] = {s.st_atimespec, s.st_mtimespec};
  snprintf(name, sizeof name, "/dev/fd/%d", f);
  printf("mode by number: %d\n", chmod(name, s.st_mode & 07777) == 0 ? 0 : errno);
  printf("times by number: %d\n", utimensat(AT_FDCWD, name, same, 0) == 0 ? 0 : errno);
  return 0;
}

int main(int argc, char **argv) {
  if (argc != 3) {
    printf("%d\n", getpriority(PRIO_PROCESS, (id_t)getppid()));
    return 0;
  }
  if (strcmp(argv[1], "program") == 0) return by_number(argv[2]);
  errno = 0;
  int same = setpriority(PRIO_PROCESS, (id_t)atoi(argv[1]), atoi(argv[2]));
  printf("priority of another: %d\n", same == 0 ? 0 : errno);
  printf("search of the disk: %d\n", search());
  printf("lock on a system file: %d\n", lock());
  return 0;
}
