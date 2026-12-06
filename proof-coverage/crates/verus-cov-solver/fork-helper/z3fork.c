// z3fork: a Z3 that reads a query once and runs each Check in a fork.
//
// It speaks the Z3Session protocol on stdin and stdout: blocks of SMT-LIB2
// commands, each ended by the line `(echo "verus-cov-done-3f9c")`, each
// answered up to that sentinel. Two commands, each a block of its own, are
// not SMT-LIB:
//
//   (verus-cov-fork)   fork; the child answers the following blocks, the
//                      parent waits for it
//   (verus-cov-exit)   in a child: answer and exit; the parent reads again
//
// The session sends the options and the query once, then for each Check
// `(verus-cov-fork)`, the check commands and `(verus-cov-exit)`. Every child
// starts from the same parsed state, so a Check's result does not depend on
// the Checks before it, as with `(reset)` and the query sent again, without
// the parsing.
//
// A SIGINT to the parent is passed to the child. While the child solves, Z3's
// own handler answers it (`unknown`); otherwise the child exits. When a child
// ends without `(verus-cov-exit)`, the parent prints an error and the
// sentinel, so the session never waits for a dead child. A child exits when
// its parent is gone.
//
// Linked against libz3 of the same build as the `z3` executable. The Z3
// context is created only when the first command other than `set-option`
// arrives, after every `(set-option :module.name value)` and
// `(set-option :auto_config value)` seen so far has also been set as a global
// parameter: the executable reads them as global parameters before it builds
// its solver, and the library's context copies some of them when it is
// created. With that, results and resource counts are the executable's
// (README of this directory).
#include <errno.h>
#include <pthread.h>
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <unistd.h>
#include <z3.h>

static Z3_context ctx;
static volatile sig_atomic_t child_pid = 0;
static const char SENT[] = "(echo \"verus-cov-done-3f9c\")";
static const char SENT_OUT[] = "verus-cov-done-3f9c\n";

static void on_int_parent(int s) {
    (void)s;
    if (child_pid > 0) kill((pid_t)child_pid, SIGINT);
}
static void on_int_child(int s) {
    (void)s;
    _exit(3);
}
static void on_error(Z3_context c, Z3_error_code e) {
    (void)c;
    (void)e;
}

static void *watch(void *a) {
    pid_t parent = (pid_t)(long)a;
    for (;;) {
        usleep(100000);
        if (getppid() != parent) _exit(1);
    }
    return NULL;
}

static char *buf;
static size_t len, cap, scanned, line_start;

// The next block, sentinel line included, or NULL at end of input.
static char *read_block(void) {
    size_t sl = strlen(SENT);
    for (;;) {
        for (; scanned < len; scanned++) {
            if (buf[scanned] != '\n') continue;
            size_t l = scanned - line_start;
            if (l == sl && memcmp(buf + line_start, SENT, sl) == 0) {
                size_t n = scanned + 1;
                char *b = malloc(n + 1);
                if (!b) _exit(2);
                memcpy(b, buf, n);
                b[n] = 0;
                memmove(buf, buf + n, len - n);
                len -= n;
                scanned = 0;
                line_start = 0;
                return b;
            }
            line_start = scanned + 1;
        }
        if (cap - len < (1 << 20)) {
            cap = cap * 2 + (1 << 20);
            buf = realloc(buf, cap);
            if (!buf) _exit(2);
        }
        ssize_t k = read(0, buf + len, cap - len);
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) return NULL;
        len += (size_t)k;
    }
}

static void put(const char *s) {
    size_t n = strlen(s);
    while (n > 0) {
        ssize_t k = write(1, s, n);
        if (k < 0 && errno == EINTR) continue;
        if (k <= 0) _exit(2);
        s += k;
        n -= (size_t)k;
    }
}

static int is_cmd(const char *b, const char *cmd) {
    size_t n = strlen(cmd);
    return strncmp(b, cmd, n) == 0 && b[n] == '\n';
}

// The blocks answered before the context exists: only `set-option` lines.
static char *pending;
static size_t pending_len;

// Whether every line of `b` is blank, the sentinel, or a `set-option`.
static int only_options(const char *b) {
    while (*b) {
        const char *e = strchr(b, '\n');
        size_t n = e ? (size_t)(e - b) : strlen(b);
        if (n > 0 && !(n == strlen(SENT) && memcmp(b, SENT, n) == 0) &&
            strncmp(b, "(set-option ", 12) != 0)
            return 0;
        b += n + (e ? 1 : 0);
    }
    return 1;
}

// Set as global parameters the options of `b` that the executable reads as
// global ones: `(set-option :a.b v)` and `(set-option :auto_config v)`.
static void set_globals(const char *b) {
    while (*b) {
        const char *e = strchr(b, '\n');
        size_t n = e ? (size_t)(e - b) : strlen(b);
        // sscanf on a copy of the line: on the block it may scan to its end
        char line[300], name[128], value[128];
        if (n < sizeof line && strncmp(b, "(set-option :", 13) == 0) {
            memcpy(line, b, n);
            line[n] = 0;
            if (sscanf(line, "(set-option :%127[^ )] %127[^ )])", name, value) == 2 &&
                (strchr(name, '.') || strcmp(name, "auto_config") == 0))
                Z3_global_param_set(name, value);
        }
        b += n + (e ? 1 : 0);
    }
}

// Create the context, with the options of the pending blocks and of `b`
// (the block about to be evaluated, or NULL) as global parameters, then
// evaluate the pending blocks; an answer of theirs (an error) is printed.
static void ensure_ctx(const char *b) {
    if (ctx) return;
    // The z3 executable writes warnings to standard error, where the session
    // does not read them; the library would put them in the answers.
    Z3_global_param_set("warning", "false");
    if (pending) set_globals(pending);
    if (b) set_globals(b);
    Z3_config cfg = Z3_mk_config();
    ctx = Z3_mk_context(cfg);
    Z3_del_config(cfg);
    Z3_set_error_handler(ctx, on_error);
    if (pending) {
        put(Z3_eval_smtlib2_string(ctx, pending));
        free(pending);
        pending = NULL;
    }
}

int main(void) {
    signal(SIGINT, on_int_parent);
    sigset_t sigint, old;
    sigemptyset(&sigint);
    sigaddset(&sigint, SIGINT);
    int child = 0;
    for (;;) {
        char *b = read_block();
        if (!b) {
            // end of input: what is left has no sentinel (a version query)
            if (len > 0) {
                buf = realloc(buf, len + 1);
                if (!buf) _exit(2);
                buf[len] = 0;
                ensure_ctx(buf);
                put(Z3_eval_smtlib2_string(ctx, buf));
            }
            _exit(0);
        }
        if (is_cmd(b, "(verus-cov-fork)")) {
            free(b);
            if (child || len != 0) {
                put("(error \"verus-cov-fork: in a child, or input is waiting\")\n");
                put(SENT_OUT);
                continue;
            }
            ensure_ctx(NULL);
            // no SIGINT between the fork and the parent knowing the child
            sigprocmask(SIG_BLOCK, &sigint, &old);
            pid_t p = fork();
            if (p < 0) {
                sigprocmask(SIG_SETMASK, &old, NULL);
                put("(error \"verus-cov-fork: fork failed\")\n");
                put(SENT_OUT);
                continue;
            }
            if (p == 0) {
                child = 1;
                pid_t parent = getppid();
                signal(SIGINT, on_int_child);
                sigprocmask(SIG_SETMASK, &old, NULL);
                pthread_t t;
                pthread_create(&t, NULL, watch, (void *)(long)parent);
                put(SENT_OUT);
                continue;
            }
            child_pid = p;
            sigprocmask(SIG_SETMASK, &old, NULL);
            int st = 0;
            while (waitpid(p, &st, 0) < 0 && errno == EINTR) {
            }
            child_pid = 0;
            if (!(WIFEXITED(st) && WEXITSTATUS(st) == 0)) {
                put("(error \"verus-cov-fork: the check process ended\")\n");
                put(SENT_OUT);
            }
            continue;
        }
        if (child && is_cmd(b, "(verus-cov-exit)")) {
            free(b);
            put(SENT_OUT);
            _exit(0);
        }
        if (!ctx && only_options(b)) {
            // keep it, without its sentinel line, for when the context exists
            size_t n = strlen(b) - strlen(SENT) - 1;
            pending = realloc(pending, pending_len + n + 1);
            if (!pending) _exit(2);
            memcpy(pending + pending_len, b, n);
            pending_len += n;
            pending[pending_len] = 0;
            free(b);
            put(SENT_OUT);
            continue;
        }
        ensure_ctx(b);
        Z3_string out = Z3_eval_smtlib2_string(ctx, b);
        free(b);
        put(out);
    }
}
