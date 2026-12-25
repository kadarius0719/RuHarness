# What a C project's own tests ordinarily do, each thing checked by its result.
# Started in the copy by `own-tests run` (tests/own_tests.rs), so inside the
# confinement: the profile allows an act only because a line that must work
# fails without it (harness-oracle, sandbox.rs, `render_own_tests_profile`).
# Prints "ok: <name>", or "NO: <name>" with what was seen.
# With an argument it runs only the checks whose name holds that text.
only=${1-}
mkdir needs && cd needs || exit 1

# check <name> <lines of shell> <what they must print>
check() {
  case $1 in *"$only"*) ;; *) return ;; esac
  seen=$(eval "$2" 2>&1)
  if [ "$seen" = "$3" ]; then
    echo "ok: $1"
  else
    echo "NO: $1"
    printf '%s\n' "$seen" | tail -n 12 | sed 's/^/    | /'
  fi
}

printf 'b 2\na 1\nc 3\n' > in
check awk "awk '{ s += \$2 } END { print s }' in" 6
check sed "sed -n 's/^a /x/p' in" x1
check grep "grep -c '[ab]' in" 2
check find "mkdir -p d/e && : > d/e/f && find d -type f" d/e/f
check xargs "printf '1 2 3' | xargs -n 1 echo n" "n 1
n 2
n 3"
check sort "sort in | head -n 1; sort in | tail -n 1" "a 1
c 3"
check tr "echo abc | tr a-c A-C" ABC
check cut "cut -d' ' -f1 in | tr -d '\n'" bac
check wc "wc -l < in | tr -d ' '" 3
check cmp "cat in > in2 && cmp in in2 && echo same; echo x >> in2; cmp -s in in2 || echo other" "same
other"
check diff "sort in | diff - in; echo \$?" "1d0
< a 1
2a2
> a 1
1"
check tee "echo x | tee t1 t2; cat t1 t2 | wc -l | tr -d ' '" "x
2"
check od "printf 'AB' | od -An -tx1 | tr -d ' \n'" 4142
check md5 "printf abc | md5" 900150983cd24fb0d6963f7d28e17f72
check shasum "printf abc | shasum" "a9993e364706816aba3e25717850c26c9cd0d89d  -"
check date "date -u -r 0 +%Y; date +%Y | grep -c '^20'" "1970
1"
check uname "uname -s" Darwin
check id "[ \$(id -u) -gt 0 ] && echo user" user
check stat "stat -f %z in" 12
check df "df . | wc -l | tr -d ' '" 2
check touch "touch -t 200001010000 old && stat -f %Sm -t %Y old" 2000
check chmod "chmod 600 old && stat -f %Lp old" 600
check mv "echo m > m1 && mv m1 m2 && cat m2; [ -e m1 ] || echo gone" "m
gone"
check rm "mkdir -p r/e && : > r/e/f && rm -r r && [ ! -e r ] && echo gone" gone
check cp "mkdir -p c1/x && echo c > c1/x/f && cp -R c1 c2 && cat c2/x/f && cp -p old old2 && stat -f '%Lp %Sm' -t %Y old2" "c
600 2000"
check link "ln -s in soft && readlink soft && head -n 1 soft; ln in hard && stat -f %l hard" "in
b 2
2"
check clone "cp -c in cloned && cmp in cloned && echo same" same
check tar "tar -cf a.tar in c1 && mkdir un && tar -xf a.tar -C un && cat un/c1/x/f && cmp in un/in && echo same" "c
same"
check gzip "gzip -c in > in.gz && gunzip -c in.gz | cmp - in && echo same; tar -czf a.tgz in && tar -tzf a.tgz" "same
in"
check mktemp "f=\$(mktemp) && echo x > \"\$f\" && cat \"\$f\"; d=\$(mktemp -d) && echo y > \"\$d/f\" && cat \"\$d/f\"" "x
y"
check mkfifo "mkfifo p; (echo through > p) & cat p; wait" through
check background "(sleep 0.1; echo two) & echo one; wait; echo three" "one
two
three"
check kill "sleep 600 & kill \$!; wait \$! 2> /dev/null; echo \$?" 143
check trap "sh -c 'trap \"echo caught\" USR1; kill -USR1 \$\$; echo after'; sh -c 'trap \"echo at the end\" EXIT'" "caught
after
at the end"
check nice "nice -n 5 true && now=\$(perl -e 'print getpriority(0, 0)') &&
echo \$((\$(nice -n 5 perl -e 'print getpriority(0, 0)') - now))" 5
check ulimit "ulimit -n 100 && ulimit -n" 100
check devices "head -c 8 /dev/urandom | wc -c | tr -d ' '; head -c 8 /dev/zero | od -An -tx1 | tr -d ' \n'; echo x > /dev/null" "8
0000000000000000"
check script "printf '#!/bin/sh\necho by \$1\n' > s.sh && chmod +x s.sh && ./s.sh name" "by name"
check perl "perl -e 'print 6 * 7, \"\\n\"'" 42

cat > hello.c <<'C'
#include <locale.h>
#include <math.h>
#include <stdio.h>
#include <time.h>
int half(int n);
int main(void) {
  time_t day = 86400;
  setlocale(LC_ALL, "");
  printf("%d %.1f %d\n", half(42), sqrt(16.0), localtime(&day)->tm_year);
  return 0;
}
C
echo 'int half(int n) { return n / 2; }' > half.c
# The first use of a compiler in a new home may say something of its own.
check cc "cc -Wall -O2 -g -o hello hello.c half.c -lm 2> said && ./hello" "21 4.0 70"
check archive "cc -c half.c && ar rcs libhalf.a half.o && ranlib libhalf.a && ar t libhalf.a | grep -c half.o && cc -o hello2 hello.c -L. -lhalf && ./hello2" "1
21 4.0 70"
printf 'all: x1 x2\nx1 x2:\n\t@sleep 0.1; echo $@ > $@\n' > jobs.mk
check make "make -s -j2 -f jobs.mk && cat x1 x2 && make -f jobs.mk | grep -c 'Nothing to be done'" "x1
x2
1"
cat > thrown.cc <<'C'
#include <iostream>
#include <stdexcept>
#include <string>
#include <vector>
int main() {
  std::vector<std::string> v = {"caught"};
  try {
    throw std::runtime_error("it");
  } catch (const std::exception &e) {
    std::cout << v[0] << " " << e.what() << std::endl;
  }
}
C
check c++ "c++ -std=c++17 -o thrown thrown.cc && ./thrown" "caught it"
cat > load.c <<'C'
#include <dlfcn.h>
#include <stdio.h>
int main(void) {
  void *lib = dlopen("./libhalf.dylib", RTLD_NOW);
  if (lib == NULL) { puts(dlerror()); return 1; }
  int (*half)(int) = (int (*)(int))dlsym(lib, "half");
  printf("loaded %d\n", half(10));
  return dlclose(lib);
}
C
check dlopen "cc -dynamiclib -o libhalf.dylib half.c && cc -o load load.c && ./load" "loaded 5"

cat > acts.c <<'C'
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <spawn.h>
#include <stdio.h>
#include <string.h>
#include <sys/file.h>
#include <sys/mman.h>
#include <sys/resource.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <unistd.h>
extern char **environ;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static int sum;
static volatile sig_atomic_t caught;
static void on_signal(int s) { caught = s; }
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
static int maps(void) {
  int f = open("mapped", O_RDWR | O_CREAT | O_TRUNC, 0644);
  if (f < 0 || ftruncate(f, 4096)) return 0;
  char *m = mmap(NULL, 4096, PROT_READ | PROT_WRITE, MAP_SHARED, f, 0);
  char *a = mmap(NULL, 1 << 20, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANON, -1, 0);
  if (m == MAP_FAILED || a == MAP_FAILED) return 0;
  strcpy(m, "in the file");
  strcpy(a, "nowhere");
  char back[12] = {0};
  if (msync(m, 4096, MS_SYNC) || pread(f, back, 11, 0) != 11) return 0;
  return strcmp(back, "in the file") == 0 && munmap(m, 4096) == 0 &&
         mprotect(a, 1 << 20, PROT_READ) == 0 && munmap(a, 1 << 20) == 0;
}
static int starts(void) {
  char *argv[] = {"sh", "-c", "exit 7", NULL};
  int s = 0;
  pid_t p = fork();
  if (p == 0) { execv("/bin/sh", argv); _exit(1); }
  if (p < 0 || waitpid(p, &s, 0) != p || WEXITSTATUS(s) != 7) return 0;
  if (posix_spawn(&p, "/bin/sh", NULL, NULL, argv, environ)) return 0;
  return waitpid(p, &s, 0) == p && WEXITSTATUS(s) == 7;
}
static int polls(void) {
  int p[2];
  char c = 0;
  if (pipe(p) || write(p[1], "x", 1) != 1) return 0;
  struct pollfd f = {p[0], POLLIN, 0};
  return poll(&f, 1, 1000) == 1 && read(p[0], &c, 1) == 1 && c == 'x';
}
static int sockets(void) {
  int s[2];
  char c = 0;
  return socketpair(AF_UNIX, SOCK_STREAM, 0, s) == 0 && send(s[0], "y", 1, 0) == 1 &&
         recv(s[1], &c, 1, 0) == 1 && c == 'y';
}
static int limits(void) {
  struct rlimit l;
  struct rusage u;
  if (getrlimit(RLIMIT_NOFILE, &l)) return 0;
  l.rlim_cur = 64;
  if (setrlimit(RLIMIT_NOFILE, &l) || getrlimit(RLIMIT_NOFILE, &l)) return 0;
  return l.rlim_cur == 64 && getrusage(RUSAGE_SELF, &u) == 0;
}
static int signals(void) {
  struct sigaction act = {0};
  act.sa_handler = on_signal;
  sigaction(SIGUSR1, &act, NULL);
  return kill(getpid(), SIGUSR1) == 0 && caught == SIGUSR1;
}
static int locks(void) {
  struct flock l = {0};
  int f = open("locked", O_RDWR | O_CREAT, 0644), g = open("locked", O_RDWR);
  if (flock(f, LOCK_EX | LOCK_NB) || flock(g, LOCK_EX | LOCK_NB) == 0) return 0;
  l.l_type = F_WRLCK;
  l.l_whence = SEEK_SET;
  return flock(f, LOCK_UN) == 0 && fcntl(f, F_SETLK, &l) == 0;
}
/* The calls gzip and the like keep a file's time with. */
static int times(void) {
  struct timeval day[2] = {{86400, 0}, {86400, 0}};
  struct stat s;
  int f = open("dated", O_RDWR | O_CREAT, 0644);
  if (utimes("dated", day) || stat("dated", &s) || s.st_mtime != 86400) return 0;
  day[1].tv_sec = 172800;
  return futimes(f, day) == 0 && fstat(f, &s) == 0 && s.st_mtime == 172800;
}
int main(void) {
  printf("threads %d\nmmap %d\nfork, exec, wait %d\npipe, poll %d\n", threads(), maps(),
         starts(), polls());
  printf("socketpair %d\nlimits %d\nsignals %d\nflock %d\nfile time %d\n", sockets(), limits(),
         signals(), locks(), times());
  return 0;
}
C
check acts "cc -o acts acts.c && ./acts" "threads 1
mmap 1
fork, exec, wait 1
pipe, poll 1
socketpair 1
limits 1
signals 1
flock 1
file time 1"

cat > heap.c <<'C'
#include <stdio.h>
#include <stdlib.h>
int main(int argc, char **argv) {
  char *a = malloc(8);
  a[argc > 1 ? 8 : 7] = 1;
  printf("clean %d\n", a[7] == 1 && argv != NULL);
  free(a);
  return 0;
}
C
check sanitizers "cc -g -fsanitize=address,undefined -o heap heap.c && ./heap; echo \$?
SECONDS=0; ./heap past > report 2>&1; [ \$? != 0 ] && [ \$SECONDS -lt 20 ] && echo ended
grep -c 'ERROR: AddressSanitizer: heap-buffer-overflow on address 0x' report" "clean 1
0
ended
1"

cat > all.py <<'P'
import ctypes, hashlib, multiprocessing, os, socket, subprocess, tempfile, threading

def double(n):
    return 2 * n

if __name__ == "__main__":
    print(subprocess.run(["echo", "sub"], capture_output=True, text=True).stdout.strip())
    out = []
    t = threading.Thread(target=out.append, args=("thread",))
    t.start(); t.join(); print(out[0])
    with multiprocessing.Pool(2) as pool:
        print("pool", pool.map(double, [1, 2, 3]))
    with tempfile.TemporaryDirectory() as d:
        open(os.path.join(d, "f"), "w").write("x"); print("tempfile", os.listdir(d))
    a, b = socket.socketpair()
    a.sendall(b"pair"); print(b.recv(4).decode())
    print(hashlib.sha256(b"abc").hexdigest()[:8])
    print("ctypes", ctypes.CDLL(None).abs(-3))
P
check python "python3 all.py" "sub
thread
pool [2, 4, 6]
tempfile ['f']
pair
ba7816bf
ctypes 3"
echo "needs: all asked"
