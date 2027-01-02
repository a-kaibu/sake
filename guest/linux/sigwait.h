// シグナルを呼び出しで待って受け取る (`rt_sigtimedwait`) の場面。process.c が取り込む。

#ifdef __aarch64__
enum { CALL_SIGTIMEDWAIT = 137 };
#elif defined(__x86_64__)
enum { CALL_SIGTIMEDWAIT = 128 };
#else
enum { CALL_SIGTIMEDWAIT = 177, CALL_SIGTIMEDWAIT64 = 421 };
#endif

// `siginfo_t` の、送ったプロセスと子の欄まで。欄の並びは `long` の幅で替わる。
struct awaited_information {
    int number, error, code;
#if __SIZEOF_POINTER__ == 8
    int padding;
#endif
    u32 process, user;
    int status;
    u8 rest[128];
};

static struct awaited_information awaited;

static sword await_signals(const unsigned long long *set, const word *timeout) {
    for (word at = 0; at < sizeof awaited; at++) ((u8 *)&awaited)[at] = 0xab;
    return call4(CALL_SIGTIMEDWAIT, (word)set, (word)&awaited, (word)timeout, 8);
}

// 待って、取り出したシグナルと siginfo を書く。`sender` は送ったはずのプロセス。
static void awaited_once(const char *name, const unsigned long long *set, sword sender) {
    static const word at_once[2] = {0, 0};
    sword got = await_signals(set, at_once);
    number(name, got);
    if (got <= 0) return;
    number(" signal", awaited.number);
    number(" error", awaited.error);
    number(" code", awaited.code);
    number(" sender", awaited.process == (u32)sender);
    number(" user", awaited.user);
}

static void await_refusals(void) {
    static unsigned long long set = BIT(10);
    static const word at_once[2] = {0, 0}, over[2] = {0, 1000000000}, before[2] = {(word)-1, 0}, short_wait[2] = {0, 1000000};
    number("bad size", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, (word)at_once, 4));
    number("no set", call4(CALL_SIGTIMEDWAIT, 0, 0, (word)at_once, 8));
    number("bad time address", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, 1, 8));
    number("long nanoseconds", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, (word)over, 8));
    number("negative seconds", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, (word)before, 8));
    number("nothing at once", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, (word)at_once, 8));
    number("nothing in time", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, (word)short_wait, 8));
#ifdef CALL_SIGTIMEDWAIT64
    static const unsigned long long wide[2] = {0, 1000000};
    number("nothing in wide time", call4(CALL_SIGTIMEDWAIT64, (word)&set, 0, (word)wide, 8));
#endif
}

static void await_taken(void) {
    static unsigned long long set = BIT(9) | BIT(10) | BIT(12) | BIT(19) | BIT(40);
    static const word at_once[2] = {0, 0};
    sword own = call3(CALL_GETPID, 0, 0, 0);
    signal_self(10);
    awaited_once("sent", &set, own);
    call3(CALL_OWN_TKILL, own, 10, 0);
    awaited_once("directed", &set, own);
    signal_self(40);
    signal_self(12);
    signal_self(10);
    signal_self(40);
    for (int at = 0; at < 5; at++) awaited_once("in order", &set, own);
    signal_self(10);
    number("no information", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, (word)at_once, 8));
    signal_self(10);
    number("bad information", call4(CALL_SIGTIMEDWAIT, (word)&set, 1, (word)at_once, 8));
    awaited_once("taken anyway", &set, own);
#ifdef CALL_SIGTIMEDWAIT64
    static const unsigned long long wide[2] = {0, 0};
    signal_self(12);
    number("wide", call4(CALL_SIGTIMEDWAIT64, (word)&set, 0, (word)wide, 8));
#endif
}

// 子の送るシグナルと、子の終わりを、限りなく待つ。
static void await_children(void) {
    static unsigned long long set = BIT(10), ended = BIT(17);
    sword parent = call3(CALL_GETPID, 0, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        call3(CALL_KILL, (word)parent, 10, 0);
        leave(3);
    }
    number("from child", await_signals(&set, 0));
    number(" sender", awaited.process == (u32)child);
    number("child ended", await_signals(&ended, 0));
    number(" code", awaited.code);
    number(" sender", awaited.process == (u32)child);
    number(" status", awaited.status);
    reap(child);
}

// 捨てる動作のシグナルは、止めていなければ受け取れない。
static void await_ignored(void) {
    static unsigned long long set = BIT(12);
    static const word at_once[2] = {0, 0};
    static word ignore[5] = {1, 0, 0, 0, 0};
    call4(CALL_SIGPROCMASK, 1, (word)&set, 0, 8);
    call4(CALL_SIGACTION, 12, (word)ignore, 0, 8);
    signal_self(12);
    number("ignored", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, (word)at_once, 8));
    call4(CALL_SIGPROCMASK, 0, (word)&set, 0, 8);
    signal_self(12);
    number("ignored but blocked", call4(CALL_SIGTIMEDWAIT, (word)&set, 0, (word)at_once, 8));
}

#ifndef __aarch64__
// 子が `set` を待つ。親は、子が終わるまで `first` と `then` を繰り返し送る (`then` が 0 なら `first` だけ)。
static void await_interrupted(const char *name, const unsigned long long *set, word unblock, word first, word then) {
    int ready[2];
    call3(CALL_PIPE, (word)ready, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        catch_interrupts(ready[1]);
        if (unblock) {
            static unsigned long long caught = BIT(10);
            call4(CALL_SIGPROCMASK, 1, (word)&caught, 0, 8);
        }
        number(name, await_signals(set, 0));
        leave(0);
    }
    char byte;
    call3(CALL_READ, (word)ready[0], (word)&byte, 1);
    int status = 0;
    do {
        pause_for(20);
        call3(CALL_KILL, (word)child, first, 0);
        if (then) {
            pause_for(20);
            call3(CALL_KILL, (word)child, then, 0);
        }
    } while (call5(CALL_WAIT4, (word)child, (word)&status, 1, 0, 0) != child);
    number("status", status);
    call3(CALL_CLOSE, (word)ready[0], 0, 0);
    call3(CALL_CLOSE, (word)ready[1], 0, 0);
}
#endif

static void signal_waits(void) {
    static unsigned long long blocked = BIT(10) | BIT(12) | BIT(17) | BIT(40);
    call4(CALL_SIGPROCMASK, 0, (word)&blocked, 0, 8);
    await_refusals();
    await_taken();
    await_children();
    await_ignored();
#ifndef __aarch64__
    static unsigned long long other = BIT(12), caught = BIT(10);
    // 並びの外のシグナルをハンドラが受けると EINTR。
    await_interrupted("interrupted", &other, 1, 10, 0);
    // 並びの中のシグナルは、止めていなくても、ハンドラに配らずに取り出す。
    await_interrupted("taken unblocked", &caught, 1, 10, 0);
    // 止めて続けると EINTR。
    await_interrupted("stopped", &other, 0, 19, 18);
#endif
}
