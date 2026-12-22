/* The harness's stand-in for signal() and raise(), linked only into the
 * builds of a test program whose piece the person allowed to handle signals.
 * It installs nothing and sends nothing: it keeps a record of the calls, and
 * calls a handler when the test program asks, as if its signal had arrived. */
#ifndef _GNU_SOURCE
#define _GNU_SOURCE
#endif
#ifndef _DARWIN_C_SOURCE
#define _DARWIN_C_SOURCE
#endif
#include <dlfcn.h>
#include <errno.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

typedef void (*ruharness_handler)(int);
#define RUHARNESS_SIGNALS 64
#define RUHARNESS_HANDLERS 64
#define RUHARNESS_RECORD 16384

static ruharness_handler ruharness_now[RUHARNESS_SIGNALS];
static ruharness_handler ruharness_seen[RUHARNESS_HANDLERS];
static char ruharness_calls[RUHARNESS_RECORD];
static char ruharness_given[RUHARNESS_RECORD];
static size_t ruharness_used;
static int ruharness_when_set;
static int ruharness_arriving;

/* The judge turns the stand-in off for a run in which the C itself handles
 * signals differently because of how it was built. */
static int ruharness_off(void) {
    const char *v = getenv("RUHARNESS_SIGNALS");
    return v != NULL && strcmp(v, "off") == 0;
}

static void ruharness_note(const char *line) {
    static const char more[] = "and more\n";
    size_t n = strlen(line);
    if (ruharness_off()) return;
    if (ruharness_used + n + sizeof more > sizeof ruharness_calls) {
        size_t m = sizeof more - 1;
        if (ruharness_used < m
            || memcmp(ruharness_calls + ruharness_used - m, more, m) != 0) {
            memcpy(ruharness_calls + ruharness_used, more, m);
            ruharness_used += m;
        }
        return;
    }
    memcpy(ruharness_calls + ruharness_used, line, n);
    ruharness_used += n;
}

/* A handler's number: 1 for the first one given to signal(), and so on. */
static int ruharness_number(ruharness_handler h) {
    int i;
    for (i = 0; i < RUHARNESS_HANDLERS; i++) {
        if (ruharness_seen[i] == NULL) ruharness_seen[i] = h;
        if (ruharness_seen[i] == h) return i + 1;
    }
    return RUHARNESS_HANDLERS + 1;
}

static int ruharness_deliver(int sig) {
    ruharness_handler h;
    int before = ruharness_arriving;
    if (ruharness_off() || sig <= 0 || sig >= RUHARNESS_SIGNALS) return 0;
    h = ruharness_now[sig];
    if (h == SIG_DFL || h == SIG_IGN) return 0;
    ruharness_arriving = 1;
    h(sig);
    ruharness_arriving = before;
    return 1;
}

void (*signal(int sig, void (*handler)(int)))(int) {
    char line[64];
    ruharness_handler before;
    if (sig <= 0 || sig >= NSIG || sig >= RUHARNESS_SIGNALS || handler == SIG_ERR
        || ((sig == SIGKILL || sig == SIGSTOP) && handler != SIG_DFL)) {
        snprintf(line, sizeof line, "signal %d refused\n", sig);
        ruharness_note(line);
        errno = EINVAL;
        return SIG_ERR;
    }
    if (handler == SIG_DFL) {
        snprintf(line, sizeof line, "signal %d default\n", sig);
    } else if (handler == SIG_IGN) {
        snprintf(line, sizeof line, "signal %d ignore\n", sig);
    } else {
        snprintf(line, sizeof line, "signal %d handler %d\n", sig, ruharness_number(handler));
    }
    ruharness_note(line);
    before = ruharness_now[sig];
    ruharness_now[sig] = handler;
    if (sig == ruharness_when_set && handler != SIG_DFL && handler != SIG_IGN) {
        ruharness_when_set = 0;
        ruharness_deliver(sig);
    }
    return before;
}

int raise(int sig) {
    char line[64];
    snprintf(line, sizeof line, "raise %d\n", sig);
    ruharness_note(line);
    if (sig < 0 || sig >= NSIG) {
        errno = EINVAL;
        return -1;
    }
    return 0;
}

/* A handler that ends the program ends the run: with the status it gave said
 * on stdout, and an end the judge takes as a run that ended well. */
void exit(int status) {
    void (*real)(int);
    *(void **)&real = dlsym(RTLD_NEXT, "exit");
    if (ruharness_arriving) {
        ruharness_arriving = 0;
        printf("the handler ended the program with exit status %d\n", status & 255);
        status = 0;
    }
    if (real != NULL) real(status);
    abort();
}

/* What the test program may call; its question says how. */
const char *ruharness_signal_record(void) {
    memcpy(ruharness_given, ruharness_calls, ruharness_used);
    ruharness_given[ruharness_used] = '\0';
    ruharness_used = 0;
    return ruharness_given;
}

int ruharness_signal_arrives(int sig) {
    return ruharness_deliver(sig);
}

void ruharness_signal_arrives_when_set(int sig) {
    ruharness_when_set = sig;
}
