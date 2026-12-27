/*
 * heldrun: one run of a program that may make a second process: a piece's test
 * program in the run profile, the runner of the benchmark's scorer in the score
 * profile, and `cargo` as it builds that scorer, with all it starts, in the
 * scorer build's profile (docs/SCHEMAS.md, "The confinements of what the harness
 * runs"). The harness starts it, outside the sandbox, and takes its end as the
 * run's end.
 *
 *   heldrun run <inside> <outside> <beside> <witness> <argv...>
 *
 * `argv` is the whole command, `/usr/bin/sandbox-exec -p <profile> <program>`.
 * <inside> and <beside> are two empty folders of the harness's that the run may
 * not write; <outside> is the person's home folder. <witness> are the lines by
 * which the witness's rules (below) are more than <profile>.
 * The program gets heldrun's own environment, working folder, standard output and
 * standard error, and an empty standard input; heldrun's descriptor 0 is a
 * socket to the harness.
 *
 * heldrun itself leads a new session, and the program a group in it, of which
 * heldrun is no member. So the group can hold nothing but what descends from
 * this heldrun, for no process joins a group of another session. And the
 * program leads no session, as it led none when the harness itself started it:
 * its group has a parent outside it in its session, which is what lets SIGTSTP
 * and its like stop a program, and `setpgid(0, 0)` tell a group's leader 0.
 *
 * The system is asked to say when the program makes a process BEFORE it is let
 * go: a run that made none is known to have made none, and nothing is searched.
 *
 * When the program has ended it is not waited for yet. Until it is, its number
 * stays its own, and so does that of the group it led: whatever is in that
 * group can only be of this run. When it made a process, that group is killed,
 * and then what left it, found by the system's answers (`run_end.c`). Before
 * the program is let go, and again before those answers are used, they are
 * asked for heldrun itself and for the harness, which are not of the run. And
 * before they are used they are asked for a witness, which is as one of the
 * run: heldrun once more, as `heldrun witness`, in the run's own rules and the
 * lines <witness>, which let that one program start and nothing else. The
 * program itself never has those lines. When one of the answers is wrong, or
 * no witness can be had, no process is signalled on such answers, and the run
 * ends in an error.
 *
 * The run is stopped when the harness closes its side of the socket, when the
 * harness is gone, and at SIGTERM, SIGINT and SIGHUP: the program is killed,
 * and the same follows.
 *
 * To the harness, a line each: `started` (its clock begins), `ended` (the
 * program ended without being stopped; its clock ends), and the record:
 *   `status <what waitpid gave> `, `forked <0 or 1>`, `witness <1 when one was
 *   recognised>`, `lists <how many lists of processes were made>`, `left <how
 *   many could not be killed>`, `end`;
 * or `unstarted <why>`, `end`: no program was started, for the same reason for
 * which the harness itself could have started none; or `error <why>`, `end`;
 * with `alive` between them when processes of the run may still be there.
 *
 *   heldrun sweep <inside> <outside> <beside>
 *
 * kills what is left of a run whose heldrun was itself killed; it ends with 0
 * only when nothing of the run is found any more.
 *
 *   heldrun witness
 *
 * says one byte to its standard output, and ends when its standard input does.
 *
 * Built from this text after `send_signal.c`, by which every signal goes, and
 * `run_end.c`.
 */
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/event.h>
#include <sys/wait.h>
#include <unistd.h>

extern char **environ;

#define SOCKET 0
/* How long the group is killed again and again before the sweep, which finds
 * its processes too, takes over. */
#define GROUP_MS 2000
/* How long the witness may take to say that it runs, and then to end: long, for
 * a busy computer must not make an error of a run. */
#define WITNESS_MS 10000
#define WITNESS_ENDS_MS 10000
/* How long it is tried again to make the witness when the system has room for
 * no more processes: the run's own may have filled it, and those of its group
 * were just ended. */
#define ROOM_MS 5000

/* What asks heldrun to stop, and SIGPIPE, which must not end it: ignored
 * here, and given back to the program as they were. */
static const int SIGNALS[] = {SIGTERM, SIGINT, SIGHUP, SIGPIPE};
#define N_SIGNALS 4
#define N_STOPS 3
static struct sigaction before[N_SIGNALS];
/* What was to happen at a child's end: here its number is kept until it is
 * waited for, whatever was inherited. */
static struct sigaction before_child;

static void say(const char *text) {
  size_t left = strlen(text);
  while (left > 0) {
    ssize_t n = write(SOCKET, text, left);
    if (n < 0 && errno == EINTR) continue;
    if (n <= 0) return; /* the harness is gone: what is to do is done */
    text += n;
    left -= (size_t)n;
  }
}

/* `what`, and the system's own word for `e` when there is one, as the record
 * `kind`. */
static int give_up(const char *kind, const char *what, int e, int alive) {
  char line[512];
  snprintf(line, sizeof line, "%s %s%s%s\n%send\n", kind, what,
           e ? ": " : "", e ? strerror(e) : "", alive ? "alive\n" : "");
  say(line);
  return 1;
}

/* A pipe that no program started here gets an end of. */
static int own_pipe(int ends[2]) {
  if (pipe(ends) != 0) return -1;
  return fcntl(ends[0], F_SETFD, FD_CLOEXEC) == -1 ||
                 fcntl(ends[1], F_SETFD, FD_CLOEXEC) == -1
             ? -1
             : 0;
}

static int watch(int kq, uintptr_t what, int16_t filter, uint16_t flags,
                 uint32_t notes) {
  struct kevent e;
  EV_SET(&e, what, filter, EV_ADD | flags, notes, 0, NULL);
  return kevent(kq, &e, 1, NULL, 0, NULL);
}

/* Why the system's answers cannot be used, or NULL: heldrun itself and the
 * harness (when it is still there) are not of the run, and the answers must
 * say so. */
static const char *answers_are_wrong(const struct marks *m, pid_t harness) {
  if (!beside_is_there(m))
    return "the empty folder beside the run's cannot be read";
  if (answers_as_the_run(getpid(), m))
    return "the launcher itself would be taken for the run";
  if (harness > 1 && getppid() == harness && answers_as_the_run(harness, m))
    return "the harness itself would be taken for the run";
  return NULL;
}

/* As they were, for what is started. */
static void signals_back(void) {
  for (int i = 0; i < N_SIGNALS; i++) sigaction(SIGNALS[i], &before[i], NULL);
  sigaction(SIGCHLD, &before_child, NULL);
}

/* The program's side: it waits for the go, and becomes the program. What fails
 * is told through `fault`, which closes when the program starts. */
static void start(char **argv, const int go[2], const int fault[2]) {
  char c;
  ssize_t n;
  int null, e;
  signals_back();
  close(go[1]);
  do n = read(go[0], &c, 1);
  while (n < 0 && errno == EINTR);
  if (n != 1) _exit(126);
  null = open("/dev/null", O_RDONLY);
  if (setpgid(0, 0) == 0 && null >= 0 && dup2(null, SOCKET) == SOCKET) {
    close(null);
    execve(argv[0], argv, environ);
  }
  e = errno;
  if (write(fault[1], &e, sizeof e) < 0) _exit(125);
  _exit(126);
}

/* What comes from `fd` within `ms`: 1 a byte, 0 its end, -1 neither. */
static int hear(int fd, int ms) {
  const int64_t until = now_ms() + ms;
  for (;;) {
    char c;
    struct pollfd p = {fd, POLLIN, 0};
    int64_t left = until - now_ms();
    int n = poll(&p, 1, left > 0 ? (int)left : 0);
    if (n > 0) n = (int)read(fd, &c, 1) + 1; /* 2 a byte, 1 the end, 0 a fault */
    if (n > 0) return n - 1;
    if (left <= 0) return -1;
  }
}

/* The witness's side: it becomes `sandbox-exec -p <the run's rules and `more`>
 * <this program> witness`, with nothing open but its two pipes. */
static void start_witness(char *self, char *more, char **argv, int in,
                          int out) {
  size_t room = strlen(argv[2]) + strlen(more) + 1;
  char *rules = malloc(room);
  char *command[] = {argv[0], argv[1], rules, self, "witness", NULL};
  char *nothing[] = {NULL};
  signals_back();
  if (rules != NULL && dup2(in, 0) == 0 && dup2(out, 1) == 1) {
    snprintf(rules, room, "%s%s", argv[2], more);
    execve(command[0], command, nothing);
  }
  _exit(126);
}

/* Why the answers for a process that is in the run's rules cannot be used, or
 * NULL: a witness (above) must be told for one of the run. It is this
 * program's own child, and is gone when this returns: it ends when its pipe
 * does, and is killed, by its own number, when it does not. */
static const char *no_witness(char *self, const struct marks *m, char *more,
                              char **argv) {
  int in[2], out[2];
  if (own_pipe(in) != 0 || own_pipe(out) != 0)
    return "a pipe for the witness";
  pid_t witness = fork();
  for (int64_t until = now_ms() + ROOM_MS;
       witness < 0 && errno == EAGAIN && now_ms() < until; witness = fork())
    nap(20);
  if (witness < 0) return "the witness could not be started";
  if (witness == 0) start_witness(self, more, argv, in[0], out[1]);
  close(in[0]);
  close(out[1]);
  const char *wrong = NULL;
  if (hear(out[0], WITNESS_MS) != 1)
    wrong = "the witness did not start";
  else if (!of_the_run(witness, m))
    wrong = "a process of the run is not told from others";
  close(in[1]);
  if (hear(out[0], WITNESS_ENDS_MS) != 0) send_signal(witness, 0, SIGKILL);
  close(out[0]);
  int status;
  if (waited(witness, &status) != 0 && wrong == NULL)
    wrong = "waiting for the witness";
  return wrong;
}

/* Kill the group `leader` led until nothing in it is left to kill. `leader`
 * was not waited for, so the number is still its own. */
static void end_group(pid_t leader) {
  int64_t until = now_ms() + GROUP_MS;
  while (send_signal(leader, 1, SIGKILL) == 0 && now_ms() < until) nap(1);
}

static int run(char *self, const struct marks *m, char *more, char **argv) {
  const pid_t harness = getppid();
  /* First of all: so the harness must not have made it lead a group. */
  if (setsid() < 0) return give_up("error", "a session", errno, 0);
  int go[2], fault[2], null;
  int kq = kqueue();
  struct sigaction keep;
  memset(&keep, 0, sizeof keep);
  keep.sa_handler = SIG_DFL;
  if (kq < 0) return give_up("error", "kqueue", errno, 0);
  if (sigaction(SIGCHLD, &keep, &before_child) != 0)
    return give_up("error", "watching for a signal", errno, 0);
  for (int i = 0; i < N_SIGNALS; i++) {
    struct sigaction ignore;
    memset(&ignore, 0, sizeof ignore);
    ignore.sa_handler = SIG_IGN;
    if ((i < N_STOPS &&
         watch(kq, (uintptr_t)SIGNALS[i], EVFILT_SIGNAL, 0, 0) != 0) ||
        sigaction(SIGNALS[i], &ignore, &before[i]) != 0)
      return give_up("error", "watching for a signal", errno, 0);
  }
  if (harness <= 1 ||
      watch(kq, (uintptr_t)harness, EVFILT_PROC, EV_ONESHOT, NOTE_EXIT) != 0 ||
      getppid() != harness)
    return give_up("error", "the harness is gone", 0, 0);
  if (watch(kq, SOCKET, EVFILT_READ, EV_ONESHOT, 0) != 0)
    return give_up("error", "watching the harness", errno, 0);
  const char *wrong = answers_are_wrong(m, harness);
  if (wrong != NULL) return give_up("error", wrong, 0, 0);
  if (own_pipe(go) != 0 || own_pipe(fault) != 0 ||
      (null = open("/dev/null", O_WRONLY | O_CLOEXEC)) < 0)
    return give_up("error", "a pipe", errno, 0);

  const pid_t child = fork();
  if (child < 0) return give_up("unstarted", "fork", errno, 0);
  if (child == 0) start(argv, go, fault);
  close(go[0]);
  close(fault[1]);
  /* The run's output ends when the run's last process does, not with heldrun;
   * and its first process is seen, for it waits. The program makes its group
   * itself too: whoever comes first, it is there before anything is done with
   * it. */
  if (setpgid(child, child) != 0 || dup2(null, 1) < 0 || dup2(null, 2) < 0 ||
      watch(kq, (uintptr_t)child, EVFILT_PROC, EV_CLEAR,
            NOTE_FORK | NOTE_EXIT) != 0) {
    int e = errno;
    close(go[1]); /* it never had its go, and ends */
    int status;
    return give_up("error", "watching the program", e,
                   waited(child, &status) != 0);
  }
  say("started\n");
  if (write(go[1], "g", 1) != 1) wrong = "the program could not be let go";
  close(go[1]);

  int forked = 0, ended = 0, stop = wrong != NULL, stopped = 0;
  while (!ended) {
    if (stop && !stopped) {
      send_signal(child, 0, SIGKILL);
      stopped = 1;
    }
    struct kevent seen[8];
    int n = kevent(kq, NULL, 0, seen, 8, NULL);
    if (n < 0 && errno != EINTR) {
      /* Nothing is heard any more: as if it had made a process. */
      wrong = "listening for the program's end";
      send_signal(child, 0, SIGKILL);
      forked = stopped = 1;
      break;
    }
    for (int i = 0; i < n; i++) {
      if (seen[i].filter != EVFILT_PROC || seen[i].ident != (uintptr_t)child) {
        stop = 1;
        continue;
      }
      if (seen[i].fflags & NOTE_EXIT) ended = 1;
      if (seen[i].fflags & NOTE_FORK) forked = 1;
    }
  }
  /* WNOWAIT: the number stays its own until the end work is done. When it is
   * not known that it does, nothing is signalled by it. */
  siginfo_t info;
  int held;
  memset(&info, 0, sizeof info);
  do held = waitid(P_PID, (id_t)child, &info, WEXITED | WNOWAIT);
  while (held != 0 && errno == EINTR);
  if (held != 0 || info.si_pid != child)
    return give_up("error", "waiting for the program", held != 0 ? errno : 0, 1);
  if (!stopped) say("ended\n");

  int left = 0, witnessed = 0;
  if (forked) {
    end_group(child);
    if (wrong == NULL) wrong = answers_are_wrong(m, harness);
    if (wrong == NULL) wrong = no_witness(self, m, more, argv);
    witnessed = wrong == NULL;
    if (witnessed) left = sweep(m);
  }
  int status = -1, e = 0;
  if (waited(child, &status) != 0)
    return give_up("error", "waiting for the program", errno, 1);
  if (wrong != NULL) return give_up("error", wrong, 0, forked);
  fcntl(fault[0], F_SETFL, O_NONBLOCK);
  if (read(fault[0], &e, sizeof e) == (ssize_t)sizeof e)
    return give_up("unstarted", argv[0], e, 0);
  char line[160];
  snprintf(line, sizeof line,
           "status %d\nforked %d\nwitness %d\nlists %d\nleft %d\nend\n", status,
           forked, witnessed, lists_made, left);
  say(line);
  return 0;
}

int main(int argc, char **argv) {
  /* From argv[6] on: sandbox-exec, `-p`, the profile, the program. */
  if (argc >= 10 && strcmp(argv[1], "run") == 0 && strcmp(argv[7], "-p") == 0) {
    const struct marks marks = {argv[2], argv[3], argv[4]};
    return run(argv[0], &marks, argv[5], argv + 6);
  }
  if (argc == 5 && strcmp(argv[1], "sweep") == 0) {
    const struct marks marks = {argv[2], argv[3], argv[4]};
    return answers_are_wrong(&marks, getppid()) == NULL && sweep(&marks) == 0
               ? 0
               : 1;
  }
  if (argc == 2 && strcmp(argv[1], "witness") == 0) {
    char c;
    if (write(1, "w", 1) != 1) return 1;
    while (read(0, &c, 1) < 0 && errno == EINTR) {
    }
    /* the end */
    return 0;
  }
  fprintf(stderr, "heldrun: started by the harness only\n");
  return 2;
}
