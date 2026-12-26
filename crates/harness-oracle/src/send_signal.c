/* The one way a program of the harness's in C sends a signal, and the one way it
 * waits for a child to the end; the source of each (`testrun.c`, `perfrun.c`,
 * `heldrun.c`) begins with this text.
 *
 * `kill` gives small numbers a meaning of their own: 0 is the caller's own
 * group, -1 is every process the caller may signal, which outside a sandbox is
 * all that the person runs, and 1 is the system's first process. -1 is also
 * what `fork` answers when it made nothing. So a process, and the leader of a
 * group, is named here by its own number, always more than 1, and anything else
 * is refused before `kill` is reached. */
#include <errno.h>
#include <signal.h>
#include <sys/types.h>
#include <sys/wait.h>

/* Send `sig` to the process `pid`, or, when `group`, to every process of the
 * group it leads. */
static int send_signal(pid_t pid, int group, int sig) {
  if (pid <= 1) {
    errno = EINVAL;
    return -1;
  }
  return kill(group ? -pid : pid, sig);
}

/* Wait for `child`, whose number is not its own any more after this, and give
 * how it ended: 0, or -1 when that is not learned. */
static int waited(pid_t child, int *status) {
  pid_t got;
  do got = waitpid(child, status, 0);
  while (got < 0 && errno == EINTR);
  return got == child ? 0 : -1;
}

