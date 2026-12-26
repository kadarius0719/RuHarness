/*
 * testrun: one run of a project's own tests (docs/SCHEMAS.md
 * "`<ledger>/own-tests/`"), started by the harness, outside the sandbox.
 *
 *   testrun run <profile> <inside> <outside> <beside> <limit ms> <cwd>
 *               <argv...>
 *
 * It starts `/usr/bin/sandbox-exec -p <profile> <argv...>` in a session of
 * its own (so there is no terminal to open), with an empty standard input,
 * standard output and standard error on testrun's own standard output, and a
 * pipe on descriptor 3 to which the command line's own shell says how each
 * line ended. When that shell ends, the limit passes, the harness closes
 * testrun's standard input (a socket) or a signal asks, every process of the
 * run is killed, also one that left its group and its session, and a record is
 * written to the socket.
 *
 * How a process of the run is told from any other: it is in the run's own
 * sandbox, which every process a sandboxed one starts is in for good. The
 * system answers what a process's sandbox lets it do (`sandbox_check`: a
 * question to the kernel by process id, nothing is attached to and nothing is
 * read of the process). Three questions, and a process is of the run only when
 * all three answers fit:
 *   - it may read <inside>, a path in the run's own folder;
 *   - it may not read <outside>, the folder the run's folder lies in: so it
 *     is in some sandbox;
 *   - it may not read <beside>, an empty folder the harness makes in the same
 *     place. A program of the person's in some other sandbox, whose rules
 *     allow what lies in the temporary folder but not that folder itself,
 *     answers the first two as the run does; it may read the neighbour too. To
 *     be taken for the run it would have to be allowed this run's random name
 *     and refused the neighbour's, and only this run's profile does that.
 *     The neighbour must be there: of a path that is not, the system says "may
 *     not" for every process, one in no sandbox too, and the question would
 *     tell nothing. So testrun first asks it of itself, and runs nothing when
 *     it may not read the neighbour.
 * Before the command is started, a `sleep` in the same profile and in a
 * session of its own must be found that way and killed, and testrun itself
 * must not be: if the system ever answers otherwise, nothing is run.
 *
 * Of the same `sleep` the system is asked whether it may take control of
 * another process, in every kind (CONTROL): once a sandbox lets that through,
 * macOS decides, and may ask the person for their password. The answer must be
 * no. It is only ever ASKED, never tried. (The answer does not show a rule that
 * allows it within the run alone; the profile's pinned text guards that.)
 *
 *   testrun sweep <inside> <outside> <beside>
 *
 * kills what is left of a run whose testrun was itself killed; it ends with 0
 * only when nothing of the run is left.
 *
 * Built from this text after `send_signal.c`, by which every signal goes.
 */
#include <errno.h>
#include <fcntl.h>
#include <libproc.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/resource.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

/* libsystem_sandbox; no header declares them. */
extern int sandbox_check(pid_t pid, const char *operation, int type, ...);
extern const int SANDBOX_CHECK_NO_REPORT;
#define FILTER_PATH 1

#define SOCKET 0
#define STATUS_FD 3
#define STATUS_MAX 1024
/* How long the killing may take before testrun says that some are left. */
#define SWEEP_MS 10000
#define CANARY_MS 10000
/* How many lists in a row must hold nothing of the run (sweep). */
#define EMPTY_LISTS 8

static volatile sig_atomic_t asked_to_stop = 0;

static void on_signal(int sig) {
  (void)sig;
  asked_to_stop = 1;
}

/* Time the computer was awake: a run is not charged for a night's sleep. */
static int64_t now_ms(void) {
  return (int64_t)(clock_gettime_nsec_np(CLOCK_UPTIME_RAW) / 1000000u);
}

static void nap(int ms) {
  struct timespec t = {ms / 1000, (long)(ms % 1000) * 1000000L};
  nanosleep(&t, NULL);
}

static void say(const char *text) {
  size_t left = strlen(text);
  while (left > 0) {
    ssize_t n = write(SOCKET, text, left);
    if (n < 0 && errno == EINTR) continue;
    if (n <= 0) return;
    text += n;
    left -= (size_t)n;
  }
}

static int fail(const char *what) {
  char line[256];
  snprintf(line, sizeof line, "error %s: %s\nend\n", what, strerror(errno));
  say(line);
  return 1;
}

/* What a process may ask of another to take control of it, to look into it, or
 * to stop it and let it go on, as sandbox_check names it. The first is there
 * on every macOS with a sandbox; a name this one does not know is answered
 * with -1 and EINVAL, and what it does not know it cannot be asked for. */
static const char *const CONTROL[] = {
    "mach-priv-task-port",          "mach-task-name",
    "mach-task-inspect",            "mach-task-read",
    "mach-task-special-port-get",   "mach-task-special-port-set",
    "mach-task-exception-port-set", "system-suspend-resume", NULL};

/* Whether `pid` may ask for control of any other process: a question to the
 * system, never the thing itself. */
static int may_take_control(pid_t pid) {
  for (int i = 0; CONTROL[i] != NULL; i++) {
    errno = 0;
    int answer = sandbox_check(pid, CONTROL[i], SANDBOX_CHECK_NO_REPORT);
    if (answer == 1) continue;
    if (i > 0 && answer == -1 && errno == EINVAL) continue;
    return 1;
  }
  return 0;
}

/* The three paths asked about (above). */
struct marks {
  const char *inside, *outside, *beside;
};

/* Whether `pid` is a process of the run. */
static int of_the_run(pid_t pid, const struct marks *m) {
  int type = FILTER_PATH | SANDBOX_CHECK_NO_REPORT;
  if (pid <= 1 || pid == getpid()) return 0;
  return sandbox_check(pid, "file-read-data", type, m->inside) == 0 &&
         sandbox_check(pid, "file-read-data", type, m->outside) == 1 &&
         sandbox_check(pid, "file-read-data", type, m->beside) == 1;
}

static int higher_first(const void *a, const void *b) {
  pid_t x = *(const pid_t *)a, y = *(const pid_t *)b;
  return (y > x) - (y < x);
}

/* Kill every process of the run the system lists now; how many there were,
 * or -1 when the list cannot be had. Every process of the run is the
 * person's: the profile lets it start nothing that becomes another user. */
static int kill_pass(const struct marks *m) {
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

/* Whether testrun itself may read the empty folder beside the run's: if not, it
 * is not there, and the third question would tell nothing. */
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

/* The child's side: a session of its own, no terminal, then the sandbox. */
static void start(const char *profile, const char *cwd, char *const *argv,
                  int argc, int out, int status) {
  static char *const env[] = {"PATH=/usr/bin:/bin:/usr/sbin:/sbin", NULL};
  struct rlimit no_core = {0, 0};
  sigset_t none;
  char **args = calloc((size_t)argc + 4, sizeof *args);
  int null = open("/dev/null", O_RDWR);
  if (args == NULL || null < 0 || setsid() < 0 || chdir(cwd) != 0) _exit(126);
  for (int sig = 1; sig < NSIG; sig++) signal(sig, SIG_DFL);
  sigemptyset(&none);
  sigprocmask(SIG_SETMASK, &none, NULL);
  setrlimit(RLIMIT_CORE, &no_core);
  umask(022);
  if (out < 0) out = null;
  /* Out of the way of 0 to 3 first, so that no dup2 closes what the next
   * one needs. */
  int hold_null = fcntl(null, F_DUPFD, 10);
  int hold_out = fcntl(out, F_DUPFD, 10);
  int hold_status = status < 0 ? -1 : fcntl(status, F_DUPFD, 10);
  if (hold_null < 0 || hold_out < 0 || dup2(hold_null, 0) < 0 ||
      dup2(hold_out, 1) < 0 || dup2(hold_out, 2) < 0)
    _exit(126);
  if (status >= 0 && dup2(hold_status, STATUS_FD) < 0) _exit(126);
  for (int fd = status < 0 ? 3 : 4; fd < 256; fd++) close(fd);
  args[0] = "sandbox-exec";
  args[1] = "-p";
  args[2] = (char *)profile;
  for (int i = 0; i < argc; i++) args[3 + i] = argv[i];
  execve("/usr/bin/sandbox-exec", args, env);
  _exit(127);
}

/* Prove that a process of the run is found and killed, whatever session it is
 * in, before anything is run that may leave one. */
static const char *canary(const char *profile, const struct marks *m,
                          const char *cwd) {
  char *argv[] = {"/bin/sleep", "600", NULL};
  if (!beside_is_there(m))
    return "the empty folder beside the run's cannot be read";
  if (of_the_run(getppid(), m))
    return "the harness itself would be taken for the run";
  pid_t pid = fork();
  if (pid < 0) return "fork failed";
  if (pid == 0) start(profile, cwd, argv, 2, -1, -1);
  int64_t until = now_ms() + CANARY_MS;
  int found = 0, gone = 0;
  while (!found && !gone && now_ms() < until && !asked_to_stop) {
    found = of_the_run(pid, m);
    if (!found) {
      gone = waitpid(pid, NULL, WNOHANG) == pid;
      nap(2);
    }
  }
  if (gone)
    return "the confinement did not start a program (this macOS may not know "
           "one of its rules)";
  int control = found && may_take_control(pid);
  if (found) sweep(m);
  /* Dead by the sweep, or by its own pid when it was not found. */
  until = now_ms() + SWEEP_MS;
  while (!gone && now_ms() < until) {
    gone = waitpid(pid, NULL, WNOHANG) == pid;
    if (!gone) nap(2);
  }
  int proved = found && gone;
  /* Once it was waited for, its number may be another process's. */
  if (!gone) {
    send_signal(pid, 0, SIGKILL);
    waitpid(pid, NULL, 0);
  }
  if (!proved) return "a process of the run was not found, or not killed";
  if (control)
    return "a program of your tests could ask for control of another one, and "
           "macOS might then ask you for your password";
  return NULL;
}

static int run(int argc, char **argv) {
  const char *profile = argv[0];
  const struct marks marks = {argv[1], argv[2], argv[3]}, *m = &marks;
  long long limit = strtoll(argv[4], NULL, 10);
  const char *cwd = argv[5];
  char line[512];
  int status[2];

  signal(SIGPIPE, SIG_IGN);
  signal(SIGTERM, on_signal);
  signal(SIGINT, on_signal);
  signal(SIGHUP, on_signal);
  const char *why = canary(profile, m, cwd);
  if (why != NULL) {
    snprintf(line, sizeof line, "error %s\nend\n", why);
    say(line);
    return 1;
  }
  if (pipe(status) != 0) return fail("pipe");
  fcntl(status[0], F_SETFL, O_NONBLOCK);

  int64_t began = now_ms();
  pid_t child = fork();
  if (child < 0) return fail("fork");
  if (child == 0) {
#ifdef TESTRUN_LATE_MS
    nap(TESTRUN_LATE_MS); /* one test's build: a command slow to begin */
#endif
    start(profile, cwd, argv + 6, argc - 6, 1, status[1]);
  }
  close(status[1]);

  const char *how = NULL;
  while (how == NULL) {
    siginfo_t info;
    struct pollfd socket = {SOCKET, POLLIN, 0};
    memset(&info, 0, sizeof info);
    /* WNOWAIT: the pid stays the child's, so its group is still the run's
     * when it is killed below. */
    if (waitid(P_PID, (id_t)child, &info, WEXITED | WNOHANG | WNOWAIT) == 0 &&
        info.si_pid == child) {
      how = "by-itself";
    } else if (now_ms() - began >= limit) {
      how = "limit";
    } else if (asked_to_stop || (poll(&socket, 1, 15) > 0 && socket.revents)) {
      how = "stopped";
    }
  }
  int64_t took = now_ms() - began;
  send_signal(child, 1, SIGKILL);
  /* By its own number too: told to stop at once, it may have no group yet, and
   * no confinement either, so that neither line beside this one finds it. It
   * was not waited for: the number is still its own. */
  send_signal(child, 0, SIGKILL);
  int left = sweep(m);
  int ended = 0;
  waitpid(child, &ended, 0);

  /* Every writer is gone: what the pipe holds is all there is. */
  char said[STATUS_MAX + 1];
  size_t n = 0;
  for (;;) {
    ssize_t got = read(status[0], said + n, STATUS_MAX - n);
    if (got < 0 && errno == EINTR) continue;
    if (got <= 0) break;
    n += (size_t)got;
  }
  said[n] = '\0';
  say(said);
  snprintf(line, sizeof line, "shell %d\nended %s\nms %lld\nleft %d\nend\n",
           WIFSIGNALED(ended) ? 128 + WTERMSIG(ended) : WEXITSTATUS(ended), how,
           (long long)took, left);
  say(line);
  return 0;
}

int main(int argc, char **argv) {
  if (argc >= 9 && strcmp(argv[1], "run") == 0) return run(argc - 2, argv + 2);
  if (argc == 5 && strcmp(argv[1], "sweep") == 0) {
    const struct marks marks = {argv[2], argv[3], argv[4]};
    return beside_is_there(&marks) && sweep(&marks) == 0 ? 0 : 1;
  }
  fprintf(stderr, "testrun: started by the harness only\n");
  return 2;
}
