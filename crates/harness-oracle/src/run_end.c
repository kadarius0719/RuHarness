/* The end of a run's processes: how one of them is told from any other process
 * of the person's, and the killing of all that are left. `testrun.c` (a
 * project's own tests; its first comment says why three questions) and
 * `heldrun.c` (a built test program, the runner of the benchmark's scorer, the
 * build of that scorer) are both built from this text, after `send_signal.c`:
 * there is one listing and one set of questions. */
#include <errno.h>
#include <libproc.h>
#include <signal.h>
#include <stdint.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>

/* libsystem_sandbox; no header declares them. */
extern int sandbox_check(pid_t pid, const char *operation, int type, ...);
extern const int SANDBOX_CHECK_NO_REPORT;
#define FILTER_PATH 1

/* How long the killing may take before it is said that some are left. */
#define SWEEP_MS 10000
/* How many lists in a row must hold nothing of the run (sweep). */
#define EMPTY_LISTS 8

/* Time the computer was awake: a run is not charged for a night's sleep. */
static int64_t now_ms(void) {
  return (int64_t)(clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000000u);
}

static void nap(int ms) {
  struct timespec t = {ms / 1000, (long)(ms % 1000) * 1000000L};
  nanosleep(&t, NULL);
}

/* The three paths asked about (above). */
struct marks {
  const char *inside, *outside, *beside;
};

/* Whether the system's three answers about `pid` are those of the run. The two
 * refusals are asked first, and what it may read last. A program that is just
 * putting itself into some other sandbox may read all three before and none
 * after: asked the other way round, it would answer as the run does when that
 * falls between the first question and the second, and it would be killed. A
 * sandbox is for good, so what was refused is refused still when the last
 * question is answered: that one process then answers all three.
 * It need not be one process: the number of one that ends meanwhile may be
 * given to a new one. So the first refusal is asked once more, last: a new
 * process in no sandbox may read the person's home folder. */
static int answers_as_the_run(pid_t pid, const struct marks *m) {
  int type = FILTER_PATH | SANDBOX_CHECK_NO_REPORT;
  return sandbox_check(pid, "file-read-data", type, m->outside) == 1 &&
         sandbox_check(pid, "file-read-data", type, m->beside) == 1 &&
         sandbox_check(pid, "file-read-data", type, m->inside) == 0 &&
         sandbox_check(pid, "file-read-data", type, m->outside) == 1;
}

/* Whether `pid` is a process of the run. */
static int of_the_run(pid_t pid, const struct marks *m) {
  return pid > 1 && pid != getpid() && answers_as_the_run(pid, m);
}

static int higher_first(const void *a, const void *b) {
  pid_t x = *(const pid_t *)a, y = *(const pid_t *)b;
  return (y > x) - (y < x);
}

/* How many lists were made: what the searching of a run came to. */
static int lists_made = 0;

/* Kill every process of the run the system lists now; how many there were,
 * or -1 when the list cannot be had. Every process of the run is the
 * person's: the profile lets it start nothing that becomes another user. */
static int kill_pass(const struct marks *m) {
  lists_made++;
  int bytes = proc_listpids(PROC_UID_ONLY, (uint32_t)getuid(), NULL, 0);
  if (bytes <= 0) return -1;
  size_t room = (size_t)bytes + 1024 * sizeof(pid_t);
  pid_t *pids = malloc(room);
  if (pids == NULL) return -1;
  bytes = proc_listpids(PROC_UID_ONLY, (uint32_t)getuid(), pids, (int)room);
  int found = bytes <= 0 ? -1 : 0;
  /* A list that fills its room may be cut: count it as one that has more. */
  if (bytes > 0 && (size_t)bytes >= room) found = 1;
  int count = bytes > 0 ? bytes / (int)sizeof(pid_t) : 0;
  /* The newest first: of processes that each start the next and end, the
   * highest number is the one still there. */
  qsort(pids, (size_t)count, sizeof *pids, higher_first);
  for (int i = 0; i < count; i++) {
    if (of_the_run(pids[i], m)) {
      send_signal(pids[i], 0, SIGKILL);
      found++;
    }
  }
  free(pids);
  return found;
}

/* Whether this program itself may read the empty folder beside the run's: if
 * not, it is not there, and the third question would tell nothing. */
static int beside_is_there(const struct marks *m) {
  return sandbox_check(getpid(), "file-read-data",
                       FILTER_PATH | SANDBOX_CHECK_NO_REPORT, m->beside) == 0;
}

/* Kill the run's processes until EMPTY_LISTS lists in a row hold none. One
 * listed before it is killed may have started another meanwhile; and one that
 * started another and ended by itself before it was asked about is not
 * counted, while the list is too old to hold the other. A chain written to
 * escape that way could in theory still be missed; it stays confined. How many
 * were left. */
static int sweep(const struct marks *m) {
  int64_t until = now_ms() + SWEEP_MS;
  for (int none = 0;;) {
    int found = kill_pass(m);
    none = found == 0 ? none + 1 : 0;
    if (none == EMPTY_LISTS) return 0;
    if (found != 0 && now_ms() >= until) return found < 0 ? 1 : found;
    nap(2);
  }
}
