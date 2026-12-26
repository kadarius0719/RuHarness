/* What a program of a C project ordinarily does while it runs, each thing
 * checked by its result. The confinements a program under test runs in must let
 * all of it work (docs/SCHEMAS.md "The confinements"): an act is allowed there
 * only because a line of this, or a test that runs a real program, fails
 * without it.
 *
 *   works <input>          one line for each thing: "ok <name>", or "NO <name>";
 *                          and two of what it may not change (`by_number`)
 *   works <input> forks    the things of a program that makes a second process
 *                          (scenario and perf let none be made)
 *   works <input> library  <input> is a library: loaded where it lies, and a
 *                          copy of it from the program's own folder
 *   works <name> told <n>  what it is told of a name that is not there, in a
 *                          folder it may not read; of a clone of a folder that
 *                          it may read and that is not its own; and by the
 *                          number <n> of a file in a folder it may not read
 *
 * <input> is a file it may read that is not in its own folder, its text
 * "input\n"; or - for none. It starts in a folder it may write. */
#include <copyfile.h>
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <fcntl.h>
#include <langinfo.h>
#include <libproc.h>
#include <locale.h>
#include <mach/mach_time.h>
#include <math.h>
#include <poll.h>
#include <pthread.h>
#include <pwd.h>
#include <semaphore.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/clonefile.h>
#include <sys/event.h>
#include <sys/file.h>
#include <sys/fsgetpath.h>
#include <sys/ioctl.h>
#include <sys/mman.h>
#include <sys/mount.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/sysctl.h>
#include <sys/time.h>
#include <sys/utsname.h>
#include <sys/wait.h>
#include <sys/xattr.h>
#include <syslog.h>
#include <time.h>
#include <unistd.h>
#include <utime.h>

static const char *input;

static int text_is(const char *path, const char *want) {
  char back[64] = {0};
  FILE *f = fopen(path, "rb");
  if (f == NULL) return 0;
  size_t n = fread(back, 1, sizeof back - 1, f);
  return fclose(f) == 0 && n == strlen(want) && strcmp(back, want) == 0;
}

static int put(const char *path, const char *text) {
  FILE *f = fopen(path, "wb");
  return f != NULL && fputs(text, f) >= 0 && fclose(f) == 0;
}

/* Files: made, filled, read, dated, given a mode, renamed, listed, removed. */
static int files(void) {
  struct stat s;
  struct utimbuf day = {86400, 86400};
  if (!put("one", "text") || !text_is("one", "text")) return 0;
  if (utime("one", &day) || stat("one", &s) || s.st_mtime != 86400) return 0;
  if (chmod("one", 0600) || chown("one", getuid(), (gid_t)-1) || stat("one", &s)) return 0;
  if ((s.st_mode & 0777) != 0600 || rename("one", "two") || access("one", F_OK) == 0) return 0;
  return truncate("two", 2) == 0 && text_is("two", "te") && remove("two") == 0;
}
static int folders(void) {
  int seen = 0;
  char here[4096];
  if (mkdir("dir", 0755) || !put("dir/file", "x")) return 0;
  DIR *d = opendir("dir");
  if (d == NULL) return 0;
  for (struct dirent *e; (e = readdir(d)) != NULL;) seen += strcmp(e->d_name, "file") == 0;
  closedir(d);
  if (seen != 1 || chdir("dir") || getcwd(here, sizeof here) == NULL || chdir("..")) return 0;
  return strcmp(strrchr(here, '/'), "/dir") == 0 && unlink("dir/file") == 0 && rmdir("dir") == 0;
}
static int names(void) {
  char to[8] = {0}, whole[4096];
  struct stat s;
  if (!put("first", "x") || link("first", "second") || stat("first", &s) || s.st_nlink != 2) return 0;
  if (symlink("first", "soft") || readlink("soft", to, 7) != 5 || realpath("soft", whole) == NULL) return 0;
  return strcmp(strrchr(whole, '/'), "/first") == 0 && unlink("first") == 0 &&
         unlink("second") == 0 && unlink("soft") == 0;
}
/* What is not there is told apart from what may not be asked. */
static int not_there(void) {
  struct stat s;
  return access("none", F_OK) == -1 && errno == ENOENT && stat("/etc/ruharness-none", &s) == -1 &&
         errno == ENOENT && fopen("/usr/share/ruharness-none", "rb") == NULL && errno == ENOENT;
}
/* Each folder above its own, up to the first. */
static int folders_above(void) {
  char here[4096];
  struct stat s;
  if (getcwd(here, sizeof here) == NULL) return 0;
  for (char *end; (end = strrchr(here, '/')) != here && end != NULL;) {
    *end = '\0';
    if (stat(here, &s) || !S_ISDIR(s.st_mode)) return 0;
  }
  return stat("..", &s) == 0 && stat("/", &s) == 0;
}
static int attributes(void) {
  char back[8] = {0};
  return put("marked", "x") && setxattr("marked", "user.works", "yes", 3, 0, 0) == 0 &&
         getxattr("marked", "user.works", back, 7, 0, 0) == 3 && strcmp(back, "yes") == 0 &&
         removexattr("marked", "user.works", 0) == 0 && unlink("marked") == 0;
}
/* A copy as Rust's `std::fs::copy` makes it: a clone, or byte by byte, with the
 * mode, the times and the rest, where the new name is taken or on another disk;
 * any other error is the copy's. */
static int copied(const char *from, const char *to) {
  int f = open(from, O_RDONLY), good = f >= 0 && fclonefileat(f, AT_FDCWD, to, 0) == 0;
  if (f >= 0 && !good && (errno == EEXIST || errno == EXDEV || errno == ENOTSUP)) {
    int t = open(to, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    good = t >= 0 && fcopyfile(f, t, NULL, COPYFILE_ALL) == 0;
    if (t >= 0) close(t);
  }
  if (f >= 0) close(f);
  return good;
}
static int copies(void) {
  if (!put("from", "text") || !copied("from", "to") || !text_is("to", "text")) return 0;
  return unlink("from") == 0 && unlink("to") == 0;
}
static int copy_over(void) {
  struct stat s;
  struct utimbuf day = {86400, 86400};
  char back[8] = {0};
  if (!put("from", "text") || !put("to", "older text") || chmod("from", 0640)) return 0;
  if (setxattr("from", "user.works", "yes", 3, 0, 0) || utime("from", &day)) return 0;
  if (!copied("from", "to") || !text_is("to", "text") || stat("to", &s)) return 0;
  if ((s.st_mode & 0777) != 0640 || s.st_mtime != 86400) return 0;
  return getxattr("to", "user.works", back, 7, 0, 0) == 3 && unlink("from") == 0 &&
         unlink("to") == 0;
}
/* A file the run may read that is neither its own nor given. */
static int system_file_copied(void) {
  struct stat one, two;
  return copied("/etc/passwd", "accounts") && stat("/etc/passwd", &one) == 0 &&
         stat("accounts", &two) == 0 && one.st_size == two.st_size && unlink("accounts") == 0;
}
/* A folder of its own, with what is in it. */
static int folder_cloned(void) {
  if (mkdir("whole", 0755) || !put("whole/file", "text")) return 0;
  if (clonefile("whole", "again", 0) || !text_is("again/file", "text")) return 0;
  return unlink("whole/file") == 0 && rmdir("whole") == 0 && unlink("again/file") == 0 &&
         rmdir("again") == 0;
}
static int temporary_files(void) {
  char name[] = "tmp.XXXXXX", there[4096];
  const char *folder = getenv("TMPDIR");
  int f = mkstemp(name);
  if (f < 0 || write(f, "x", 1) != 1 || close(f) || unlink(name) || folder == NULL) return 0;
  snprintf(there, sizeof there, "%s/works.tmp", folder);
  return put(there, "x") && unlink(there) == 0;
}
static int locks(void) {
  struct flock l = {0};
  int f = open("locked", O_RDWR | O_CREAT, 0644), g = open("locked", O_RDWR);
  if (flock(f, LOCK_EX | LOCK_NB) || flock(g, LOCK_EX | LOCK_NB) == 0) return 0;
  l.l_type = F_WRLCK;
  l.l_whence = SEEK_SET;
  return flock(f, LOCK_UN) == 0 && fcntl(f, F_SETLK, &l) == 0 && close(f) == 0 &&
         close(g) == 0 && unlink("locked") == 0;
}
static int memory(void) {
  int f = open("mapped", O_RDWR | O_CREAT | O_TRUNC, 0644);
  if (f < 0 || ftruncate(f, 4096)) return 0;
  char *m = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, f, 0);
  char *a = mmap(NULL, 1 << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
  char *big = malloc(64 << 20);
  if (m == MAP_FAILED || a == MAP_FAILED || big == NULL) return 0;
  memset(big, 1, 64 << 20);
  strcpy(m, "in the file");
  free(big);
  return msync(m, 4096, MS_SYNC) == 0 && munmap(m, 4096) == 0 && close(f) == 0 &&
         mprotect(a, 1 << 20, PROT_READ) == 0 && munmap(a, 1 << 20) == 0 && unlink("mapped") == 0;
}
static int disk(void) {
  struct statfs s;
  return statfs(".", &s) == 0 && s.f_bsize > 0;
}
static int input_read(void) {
  struct stat s;
  return stat(input, &s) == 0 && s.st_size == 6 && text_is(input, "input\n");
}
static int input_copied(void) {
  return copied(input, "copied") && text_is("copied", "input\n") && unlink("copied") == 0;
}

static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static int sum;
static void *add(void *n) {
  pthread_mutex_lock(&lock);
  sum += *(int *)n;
  pthread_mutex_unlock(&lock);
  return NULL;
}
static int threads(void) {
  pthread_t t[4];
  int n[4] = {1, 2, 3, 4};
  for (int i = 0; i < 4; i++)
    if (pthread_create(&t[i], NULL, add, &n[i])) return 0;
  for (int i = 0; i < 4; i++) pthread_join(t[i], NULL);
  return sum == 10;
}

/* The one POSIX semaphore macOS has: `sem_init` is not there. */
static int named_semaphore(void) {
  char name[32];
  snprintf(name, sizeof name, "/ruharness-works-%d", (int)getpid());
  sem_t *s = sem_open(name, O_CREAT | O_EXCL, 0600, 0);
  if (s == SEM_FAILED || sem_unlink(name)) return 0;
  return sem_post(s) == 0 && sem_wait(s) == 0 && sem_trywait(s) == -1 && errno == EAGAIN &&
         sem_close(s) == 0;
}

static volatile sig_atomic_t caught;
static void on_signal(int s) { caught = s; }
static int signals(void) {
  signal(SIGUSR1, on_signal);
  signal(SIGUSR2, on_signal);
  return kill(getpid(), SIGUSR1) == 0 && caught == SIGUSR1 && raise(SIGUSR2) == 0 &&
         caught == SIGUSR2;
}
static int timers(void) {
  struct itimerval soon = {{0, 0}, {0, 20000}};
  struct timespec nap = {2, 0};
  caught = 0;
  signal(SIGALRM, on_signal);
  return setitimer(ITIMER_REAL, &soon, NULL) == 0 && nanosleep(&nap, NULL) == -1 &&
         errno == EINTR && caught == SIGALRM;
}
static int events(void) {
  int p[2], q = kqueue();
  struct kevent e;
  struct timespec wait = {2, 0};
  char c = 0;
  if (pipe(p) || write(p[1], "x", 1) != 1) return 0;
  struct pollfd f = {p[0], POLLIN, 0};
  EV_SET(&e, 1, EVFILT_TIMER, EV_ADD | EV_ONESHOT, 0, 10, 0);
  return poll(&f, 1, 1000) == 1 && read(p[0], &c, 1) == 1 && c == 'x' &&
         kevent(q, &e, 1, &e, 1, &wait) == 1 && e.filter == EVFILT_TIMER;
}

/* As Rust's `UnixStream::pair` makes one. */
static int socket_pair(void) {
  int s[2], on = 1;
  char c = 0;
  if (socketpair(AF_UNIX, SOCK_STREAM, 0, s) || ioctl(s[0], FIOCLEX)) return 0;
  if (setsockopt(s[0], SOL_SOCKET, SO_NOSIGPIPE, &on, sizeof on)) return 0;
  return write(s[0], "x", 1) == 1 && read(s[1], &c, 1) == 1 && c == 'x' && close(s[0]) == 0 &&
         read(s[1], &c, 1) == 0 && close(s[1]) == 0;
}
static int named_pipe(void) {
  char c = 0;
  if (mkfifo("pipe", 0600)) return 0;
  int from = open("pipe", O_RDONLY | O_NONBLOCK), to = open("pipe", O_WRONLY);
  return from >= 0 && to >= 0 && write(to, "x", 1) == 1 && read(from, &c, 1) == 1 && c == 'x' &&
         close(from) == 0 && close(to) == 0 && unlink("pipe") == 0;
}

static int clocks(void) {
  struct timeval now;
  struct timespec one, two;
  if (time(NULL) < 1700000000 || gettimeofday(&now, NULL) || now.tv_sec < 1700000000) return 0;
  if (clock_gettime(CLOCK_MONOTONIC, &one) || clock_gettime(CLOCK_MONOTONIC, &two)) return 0;
  return clock() != (clock_t)-1 && mach_absolute_time() > 0 &&
         (two.tv_sec > one.tv_sec || two.tv_nsec >= one.tv_nsec);
}
/* The system's own zone (the file /etc/localtime leads to) and one asked for. */
static int time_zone(void) {
  time_t winter = 1735689600; /* 2025-01-01 00:00 UTC */
  char text[32], *own;
  tzset();
  own = tzname[0];
  if (own == NULL || own[0] == '\0' || localtime(&winter) == NULL) return 0;
  setenv("TZ", "America/New_York", 1);
  tzset();
  strftime(text, sizeof text, "%Y-%m-%d %H:%M %Z", localtime(&winter));
  unsetenv("TZ");
  tzset();
  return strcmp(text, "2024-12-31 19:00 EST") == 0;
}
static int locales(void) {
  char text[32];
  if (setlocale(LC_ALL, "") == NULL || setlocale(LC_ALL, "de_DE.UTF-8") == NULL) return 0;
  snprintf(text, sizeof text, "%.1f", 0.5);
  int good = strcmp(text, "0,5") == 0 && strcmp(nl_langinfo(CODESET), "UTF-8") == 0;
  return setlocale(LC_ALL, "C") != NULL && good;
}
/* The person's own entry: asked of the system's directory service, as the
 * file /etc/passwd does not hold it. */
static int own_account(void) {
  struct passwd *p = getpwuid(getuid());
  return p != NULL && p->pw_uid == getuid() && p->pw_name[0] != '\0' && p->pw_dir[0] == '/';
}
/* What the program sees of it: that it goes on. */
static int system_log(void) {
  openlog("works", LOG_PID, LOG_USER);
  syslog(LOG_DEBUG, "a line of RuHarness's own test");
  closelog();
  return 1;
}
static int loaded_library(void) {
  void *z = dlopen("/usr/lib/libz.1.dylib", RTLD_NOW);
  const char *(*version)(void) = z ? (const char *(*)(void))dlsym(z, "zlibVersion") : NULL;
  return version != NULL && version()[0] == '1' && dlclose(z) == 0;
}
static int system_facts(void) {
  int cores = 0;
  size_t size = sizeof cores;
  struct utsname u;
  return sysctlbyname("hw.physicalcpu", &cores, &size, NULL, 0) == 0 && cores > 0 &&
         sysconf(_SC_NPROCESSORS_ONLN) > 0 && uname(&u) == 0 && strcmp(u.sysname, "Darwin") == 0;
}
static int own_program(void) {
  char path[PROC_PIDPATHINFO_MAXSIZE];
  struct proc_bsdinfo b;
  return proc_pidpath(getpid(), path, sizeof path) > 0 && strrchr(path, '/') != NULL &&
         proc_pidinfo(getpid(), PROC_PIDTBSDINFO, 0, &b, sizeof b) == (int)sizeof b;
}
static int limits(void) {
  struct rlimit l;
  struct rusage u;
  if (getrlimit(RLIMIT_NOFILE, &l)) return 0;
  l.rlim_cur = 64;
  if (setrlimit(RLIMIT_NOFILE, &l) || getrlimit(RLIMIT_NOFILE, &l)) return 0;
  return l.rlim_cur == 64 && getrusage(RUSAGE_SELF, &u) == 0;
}
/* Its own memory and processor time, as a program that measures itself reads them. */
static int own_use(void) {
  struct rusage_info_v4 u;
  return proc_pid_rusage(getpid(), RUSAGE_INFO_V4, (rusage_info_t *)&u) == 0 &&
         u.ri_phys_footprint > 0;
}
static int own_priority(void) {
  int now = getpriority(PRIO_PROCESS, 0);
  return setpriority(PRIO_PROCESS, 0, now + 1) == 0 && getpriority(PRIO_PROCESS, 0) == now + 1;
}
/* Which error a program is told, for one that prints it: C's library leaves
 * this one behind when it finds that its output is no terminal. */
static int no_terminal(void) {
  struct winsize w;
  int f = open("/dev/null", O_RDWR), g = open("plain", O_RDWR | O_CREAT, 0644), p[2];
  if (f < 0 || g < 0 || pipe(p)) return 0;
  errno = 0;
  int good = !isatty(f) && errno == ENOTTY;
  errno = 0;
  good = good && !isatty(g) && errno == ENOTTY && ioctl(g, TIOCGWINSZ, &w) == -1 && errno == ENOTTY;
  errno = 0;
  good = good && !isatty(p[0]) && errno == ENOTTY;
  return good && ioctl(g, FIOCLEX) == 0 && close(g) == 0 && unlink("plain") == 0;
}
static int devices(void) {
  unsigned char r[8] = {0}, z[4] = {1, 1, 1, 1};
  int f = open("/dev/urandom", O_RDONLY), g = open("/dev/zero", O_RDONLY);
  return open("/dev/stdin", O_RDONLY) >= 0 && read(f, r, 8) == 8 && read(g, z, 4) == 4 && z[0] == 0 && put("/dev/null", "x") &&
         arc4random() + arc4random() != 0;
}

/* Where `-o /dev/stdout` writes: three names of what it has open already. The
 * lines are there to be found in what it printed. */
static int own_output(void) {
  return put("/dev/stdout", "through /dev/stdout\n") && put("/dev/fd/1", "through /dev/fd/1\n") &&
         put("/dev/stderr", "through /dev/stderr\n");
}

/* What it may not change by the name of a number: a file it has open for reading
 * only. Its own program, asked for the mode and the times it already has, so
 * that nothing changes in no confinement either, where both are done. */
static void by_number(void) {
  char path[PROC_PIDPATHINFO_MAXSIZE], name[32];
  struct stat s;
  int f = proc_pidpath(getpid(), path, sizeof path) > 0 ? open(path, O_RDONLY) : -1;
  if (f < 0 || fstat(f, &s)) {
    printf("NO its program open (%s)\n", strerror(errno));
    return;
  }
  const struct timespec same[2] = {s.st_atimespec, s.st_mtimespec};
  snprintf(name, sizeof name, "/dev/fd/%d", f);
  printf("its program's mode by number: %s\n",
         chmod(name, s.st_mode & 07777) ? strerror(errno) : "done");
  printf("its program's times by number: %s\n",
         utimensat(AT_FDCWD, name, same, 0) ? strerror(errno) : "done");
  close(f);
}

/* A program that makes a second process, waits for one and ends one. */
static int forks(void) {
  int s = 0, p[2];
  char c = 0;
  if (pipe(p)) return 0;
  pid_t child = fork();
  if (child == 0) _exit(write(p[1], "c", 1) == 1 ? 7 : 1);
  if (child < 0 || waitpid(child, &s, 0) != child || !WIFEXITED(s) || WEXITSTATUS(s) != 7) return 0;
  return read(p[0], &c, 1) == 1 && c == 'c';
}
static int ends_its_child(void) {
  int s = 0;
  pid_t child = fork();
  if (child == 0) {
    signal(SIGTERM, SIG_DFL);
    sleep(30);
    _exit(1);
  }
  return child > 0 && send_signal(child, 0, SIGTERM) == 0 && waitpid(child, &s, 0) == child &&
         WIFSIGNALED(s) && WTERMSIG(s) == SIGTERM;
}

/* The path and the facts of a child it made, which is there until it is told. */
static int its_child(void) {
  char path[PROC_PIDPATHINFO_MAXSIZE], c;
  struct proc_bsdinfo b;
  int s = 0, p[2];
  if (pipe(p)) return 0;
  pid_t child = fork();
  if (child == 0) {
    close(p[1]);
    _exit(read(p[0], &c, 1) == 0 ? 0 : 1);
  }
  if (child < 0) return 0;
  int told = proc_pidpath(child, path, sizeof path) > 0 && strrchr(path, '/') != NULL &&
             proc_pidinfo(child, PROC_PIDTBSDINFO, 0, &b, sizeof b) == (int)sizeof b &&
             b.pbi_ppid == (uint32_t)getpid();
  close(p[1]);
  return waitpid(child, &s, 0) == child && WIFEXITED(s) && WEXITSTATUS(s) == 0 && told;
}

/* A library with `int seven(void)` in it. */
static int loads(const char *path) {
  void *l = dlopen(path, RTLD_NOW);
  int (*seven)(void) = l ? (int (*)(void))dlsym(l, "seven") : NULL;
  return seven != NULL && seven() == 7 && dlclose(l) == 0;
}
static int library_given(void) { return loads(input); }
static int library_of_its_own(void) {
  char here[4096];
  if (!copied(input, "own.dylib") || getcwd(here, sizeof here - 16) == NULL) return 0;
  return loads(strcat(here, "/own.dylib")) && unlink("own.dylib") == 0;
}

/* The name of the file with this number, on the disk of its own folder. */
static const char *name_of(unsigned long long number) {
  static char name[4096];
  struct statfs disk;
  if (statfs(".", &disk) != 0) return "no disk";
  return fsgetpath(name, sizeof name, &disk.f_fsid, number) < 0 ? strerror(errno) : name;
}

/* What it is told, in the system's words. */
static void told(const char *number) {
  struct stat s;
  FILE *f;
  printf("is it there: %s\n", access(input, F_OK) ? strerror(errno) : "yes");
  printf("its facts: %s\n", stat(input, &s) ? strerror(errno) : "yes");
  printf("open it: %s\n", (f = fopen(input, "rb")) == NULL ? strerror(errno) : "yes");
  printf("clone a folder: %s\n",
         clonefile("/private/etc/pam.d", "pam.d", 0) ? strerror(errno) : "yes");
  printf("its name by its number: %s\n", name_of(strtoull(number, NULL, 10)));
  printf("a number of no file: %s\n", name_of(999999999999ULL));
}

static const struct {
  const char *name;
  int (*does)(void);
} ALWAYS[] = {{"files", files},
              {"folders", folders},
              {"names", names},
              {"not there", not_there},
              {"folders above", folders_above},
              {"attributes", attributes},
              {"copies", copies},
              {"a copy over a file", copy_over},
              {"a system file copied", system_file_copied},
              {"a folder of its own cloned", folder_cloned},
              {"temporary files", temporary_files},
              {"locks", locks},
              {"memory", memory},
              {"the disk's facts", disk},
              {"threads", threads},
              {"a named semaphore", named_semaphore},
              {"signals to itself", signals},
              {"timers", timers},
              {"pipes and events", events},
              {"a pair of sockets", socket_pair},
              {"a named pipe", named_pipe},
              {"clocks", clocks},
              {"time zone", time_zone},
              {"locale", locales},
              {"own account", own_account},
              {"system log", system_log},
              {"a library of the system", loaded_library},
              {"system facts", system_facts},
              {"own program", own_program},
              {"limits", limits},
              {"own use", own_use},
              {"own priority", own_priority},
              {"no terminal", no_terminal},
              {"devices", devices},
              {"its own output by name", own_output}},
  WITH_INPUT[] = {{"input read", input_read}, {"input copied", input_copied}},
  WITH_LIBRARY[] = {{"a library given", library_given},
                    {"a library of its own folder", library_of_its_own}},
  WITH_FORK[] = {{"forks", forks},
                 {"ends its child", ends_its_child},
                 {"its child's path and facts", its_child}};

int main(int argc, char **argv) {
  if (argc < 2) return 2;
  input = argv[1];
#define ASK(list)                                               \
  for (size_t i = 0; i < sizeof(list) / sizeof(list[0]); i++) { \
    errno = 0;                                                  \
    if (list[i].does())                                         \
      printf("ok %s\n", list[i].name);                          \
    else                                                        \
      printf("NO %s (%s)\n", list[i].name, strerror(errno));    \
    fflush(stdout);                                             \
  }
  if (argc > 2) {
    if (strcmp(argv[2], "told") == 0 && argc > 3) told(argv[3]);
    if (strcmp(argv[2], "library") == 0) ASK(WITH_LIBRARY)
    if (strcmp(argv[2], "forks") == 0) ASK(WITH_FORK)
    return 0;
  }
  ASK(ALWAYS)
  by_number();
  if (strcmp(input, "-") != 0) ASK(WITH_INPUT)
  return 0;
}
