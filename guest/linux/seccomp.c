// seccomp と no_new_privs の場面を引数の名前で一つ動かし、番号と番地に依らない事実を書く (同じ実行ファイルなので、命令の番地は書く)。
// i386・x86-64・Arm64。
#include "linux.h"

// 構造体の写しに、コンパイラが呼ぶ。
void *memcpy(void *to, const void *from, __SIZE_TYPE__ count) {
    for (__SIZE_TYPE__ i = 0; i < count; i++) ((volatile char *)to)[i] = ((const char *)from)[i];
    return to;
}
void *memset(void *to, int value, __SIZE_TYPE__ count) {
    for (__SIZE_TYPE__ i = 0; i < count; i++) ((volatile char *)to)[i] = (char)value;
    return to;
}

#ifdef __aarch64__
enum { CALL_SECCOMP = 277, CALL_KILL = 129, CALL_PIPE2 = 59, CALL_CLONE = 220, CALL_WAIT4 = 260, CALL_NANOSLEEP = 101, CALL_TGKILL = 131, CALL_SIGRETURN = 139, CALL_GETPID = 172, CALL_GETPPID = 173 };
#elif defined(__x86_64__)
enum { CALL_SECCOMP = 317, CALL_KILL = 62, CALL_PIPE = 22, CALL_FORK = 57, CALL_CLONE = 56, CALL_WAIT4 = 61, CALL_NANOSLEEP = 35, CALL_TGKILL = 234, CALL_SIGRETURN = 15, CALL_GETPID = 39, CALL_GETPPID = 110 };
#else
enum { CALL_SECCOMP = 354, CALL_KILL = 37, CALL_PIPE = 42, CALL_FORK = 2, CALL_CLONE = 120, CALL_WAIT4 = 114, CALL_NANOSLEEP = 162, CALL_TGKILL = 270, CALL_SIGRETURN = 119, CALL_GETPID = 20, CALL_GETPPID = 64 };
#endif

enum { SET_NO_NEW_PRIVS = 38, GET_NO_NEW_PRIVS = 39, GET_SECCOMP = 21, SET_SECCOMP = 22 };
enum { STRICT = 0, FILTER = 1, ACTION_AVAIL = 2, NOTIF_SIZES = 3 };
enum { TSYNC = 1, LOG = 2, SPEC_ALLOW = 4, NEW_LISTENER = 8, TSYNC_ESRCH = 16, WAIT_KILLABLE = 32 };
enum { SIGKILL = 9, SIGUSR1 = 10, SIGCHLD = 17, SIGSYS = 31 };
#define KILL_PROCESS 0x80000000u
#define KILL_THREAD 0u
#define TRAP 0x00030000u
#define ERRNO 0x00050000u
#define NOTIFY 0x7fc00000u
#define TRACE 0x7ff00000u
#define LOGGED 0x7ffc0000u
#define ALLOW 0x7fff0000u

struct instruction { unsigned short code; u8 taken, other; u32 value; };
struct program { unsigned short length; struct instruction *filter; };

#define STATEMENT(code, value) { (code), 0, 0, (value) }
#define JUMP(code, value, taken, other) { (code), (taken), (other), (value) }
enum { LOAD = 0x20, LOAD_LENGTH = 0x80, EQUAL = 0x15, GREATER_EQUAL = 0x35, ANY_BIT = 0x45, AND = 0x54, OR = 0x4c, RETURN = 0x06, RETURN_A = 0x16, OR_K = 0x44, TAX = 0x07 };
enum { NR = 0, ARCH = 4, IP = 8, ARGUMENT = 16 };

static void number(const char *name, sword value) {
    char line[64];
    word used = 0;
    while (name[used]) line[used] = name[used], used++;
    line[used++] = ' ';
    word left = value < 0 ? (word)-value : (word)value;
    if (value < 0) line[used++] = '-';
    char digits[24];
    int count = 0;
    do digits[count++] = (char)('0' + left % 10); while (left /= 10);
    while (count) line[used++] = digits[--count];
    line[used++] = '\n';
    put(line, used);
}

static sword prctl(word command, word second, word third, word fourth, word fifth) { return call5(SYS_prctl, command, second, third, fourth, fifth); }
static sword seccomp(word operation, word flags, void *argument) { return call3(CALL_SECCOMP, operation, flags, (word)argument); }
// 呼び出しの命令の番地はコンパイラで替わるので、この関数の中かだけを書く。
static __attribute__((noinline)) sword pid(void) { return call3(CALL_GETPID, 0, 0, 0); }
static __attribute__((noinline)) sword parent_pid(void) { return call3(CALL_GETPPID, 0, 0, 0); }
static int within(word address, sword (*function)(void)) { return address > (word)function && address - (word)function < 64; }
static void end(int code) {
    for (;;) call3(SYS_exit, (word)code, 0, 0);
}
static sword fork_process(void) {
#ifdef __aarch64__
    return call6(CALL_CLONE, SIGCHLD, 0, 0, 0, 0, 0);
#else
    return call3(CALL_FORK, 0, 0, 0);
#endif
}
static int waited(sword child) {
    int status = -1;
    sword got = call4(CALL_WAIT4, (word)child, (word)&status, 0, 0);
    number("waited", got == child);
    number("status", status);
    return status;
}
// 子で `body` を動かして、その終わり方を書く。
static void forked(void (*body)(void)) {
    sword child = fork_process();
    if (child == 0) {
        body();
        leave(0);
    }
    waited(child);
}

static sword install(struct instruction *filter, word length, word flags) {
    struct program program = { (unsigned short)length, filter };
    return seccomp(FILTER, flags, &program);
}
#define INSTALL(filter, flags) install((filter), sizeof(filter) / sizeof *(filter), (flags))

// 番号 `call` には `verdict` を返し、他は行う。
static sword answers(word call, u32 verdict, word flags) {
    struct instruction filter[] = { STATEMENT(LOAD, NR), JUMP(EQUAL, (u32)call, 0, 1), STATEMENT(RETURN, verdict), STATEMENT(RETURN, ALLOW) };
    return INSTALL(filter, flags);
}

static void queries(void) {
    number("nnp", prctl(GET_NO_NEW_PRIVS, 0, 0, 0, 0));
    number("mode", prctl(GET_SECCOMP, 0, 0, 0, 0));
    number("get extra", prctl(GET_NO_NEW_PRIVS, 1, 0, 0, 0));
    number("set two", prctl(SET_NO_NEW_PRIVS, 2, 0, 0, 0));
    number("set extra", prctl(SET_NO_NEW_PRIVS, 1, 1, 0, 0));
    number("set extra five", prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 1));
    number("set", prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0));
    number("nnp", prctl(GET_NO_NEW_PRIVS, 0, 0, 0, 0));
    static const u32 actions[] = { KILL_PROCESS, KILL_THREAD, TRAP, ERRNO, NOTIFY, TRACE, LOGGED, ALLOW, ERRNO + 1, 0x12340000 };
    for (word i = 0; i < sizeof actions / sizeof *actions; i++) {
        u32 action = actions[i];
        number("available", seccomp(ACTION_AVAIL, 0, &action));
    }
    number("available flags", seccomp(ACTION_AVAIL, 1, (void *)0));
    number("available nowhere", seccomp(ACTION_AVAIL, 0, (void *)0));
    unsigned short sizes[3] = { 0, 0, 0 };
    number("sizes", seccomp(NOTIF_SIZES, 0, sizes));
    number("notif", sizes[0]);
    number("resp", sizes[1]);
    number("data", sizes[2]);
    number("sizes flags", seccomp(NOTIF_SIZES, 1, sizes));
    number("sizes nowhere", seccomp(NOTIF_SIZES, 0, (void *)0));
    number("operation", seccomp(4, 0, (void *)0));
    number("strict flags", seccomp(STRICT, 1, (void *)0));
    number("strict argument", seccomp(STRICT, 0, (void *)1));
    number("set mode", prctl(SET_SECCOMP, 3, 0, 0, 0));
    number("set nowhere", prctl(SET_SECCOMP, 2, 0, 0, 0));
    number("filter flags", seccomp(FILTER, 64, (void *)0));
    number("filter nowhere", seccomp(FILTER, 0, (void *)0));
    number("listener sync", seccomp(FILTER, TSYNC | NEW_LISTENER, (void *)0));
    number("killable alone", seccomp(FILTER, WAIT_KILLABLE, (void *)0));
    struct program empty = { 0, (struct instruction *)0 };
    number("empty", seccomp(FILTER, 0, &empty));
    struct program long_ = { 4097, (struct instruction *)0 };
    number("too long", seccomp(FILTER, 0, &long_));
    struct program nowhere = { 1, (struct instruction *)0 };
    number("instructions null", seccomp(FILTER, 0, &nowhere));
    nowhere.filter = (struct instruction *)8;
    number("instructions nowhere", seccomp(FILTER, 0, &nowhere));
    struct instruction bad[][2] = {
        { STATEMENT(LOAD, 2), STATEMENT(RETURN, ALLOW) },
        { STATEMENT(LOAD, 64), STATEMENT(RETURN, ALLOW) },
        { STATEMENT(0x28, 0), STATEMENT(RETURN, ALLOW) },
        { STATEMENT(0x94, 2), STATEMENT(RETURN, ALLOW) },
        { STATEMENT(0x34, 0), STATEMENT(RETURN, ALLOW) },
        { STATEMENT(0x64, 32), STATEMENT(RETURN, ALLOW) },
        { STATEMENT(0x60, 0), STATEMENT(RETURN, ALLOW) },
        { STATEMENT(0x05, 1), STATEMENT(RETURN, ALLOW) },
        { JUMP(EQUAL, 0, 1, 0), STATEMENT(RETURN, ALLOW) },
        { STATEMENT(LOAD, 0), STATEMENT(LOAD, 0) },
    };
    for (word i = 0; i < sizeof bad / sizeof *bad; i++) number("bad", install(bad[i], 2, 0));
    number("mode", prctl(GET_SECCOMP, 0, 0, 0, 0));
}

// `/proc/self/status` の seccomp の行。
static void lines(void) {
    static char status[4096];
    sword file = call3(SYS_openat, (word)-100, (word)"/proc/self/status", 0);
    sword got = call3(SYS_read, (word)file, (word)status, sizeof status - 1);
    call3(SYS_close, (word)file, 0, 0);
    if (got < 0) return;
    status[got] = 0;
    const char *at = status;
    while (*at) {
        const char *line = at;
        while (*at && *at != '\n') at++;
        if (*at) at++;
        if ((line[0] == 'N' && line[1] == 'o') || (line[0] == 'S' && line[1] == 'e')) put(line, (word)(at - line));
    }
}

static void child_of_errno(void) {
    number("inherited", pid());
    number("more", answers(CALL_GETPPID, ERRNO | 5, 0));
    number("parent", call3(CALL_GETPPID, 0, 0, 0));
    lines();
}

// ERRNO の扱いと、重ねた濾過と、子への引き継ぎ。
static void errors(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    lines();
    number("install", answers(CALL_GETPID, ERRNO | 13, 0));
    number("refused", pid());
    number("allowed", call3(CALL_GETPPID, 0, 0, 0) > 0);
    // 厳しい方が勝つ。同じ扱いなら新しい方の値。
    number("looser", answers(CALL_GETPID, LOGGED, 0));
    number("still", pid());
    number("newer", answers(CALL_GETPID, ERRNO | 14, 0));
    number("newer wins", pid());
    number("zero", answers(CALL_GETPPID, ERRNO, 0));
    number("zero answer", call3(CALL_GETPPID, 0, 0, 0));
    number("large", answers(SYS_umask, ERRNO | 0xffff, 0));
    number("large errno", call3(SYS_umask, 0, 0, 0));
    forked(child_of_errno);
    lines();
}

#ifdef __aarch64__
#define NATIVE_ARCH 0xc00000b7u
#elif defined(__x86_64__)
#define NATIVE_ARCH 0xc000003eu
#else
#define NATIVE_ARCH 0x40000003u
#endif

// `struct seccomp_data` の中身を errno にして返す。
static void data(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    struct instruction argument[] = {
        STATEMENT(LOAD, NR), JUMP(EQUAL, SYS_close, 1, 0), STATEMENT(RETURN, ALLOW),
        STATEMENT(LOAD, ARGUMENT), STATEMENT(AND, 0xff), STATEMENT(OR_K, ERRNO), STATEMENT(RETURN_A, 0),
    };
    struct instruction high[] = {
        STATEMENT(LOAD, NR), JUMP(EQUAL, SYS_umask, 1, 0), STATEMENT(RETURN, ALLOW),
        STATEMENT(LOAD, ARGUMENT + 8 * 1 + 4), STATEMENT(AND, 0xff), STATEMENT(OR_K, ERRNO), STATEMENT(RETURN_A, 0),
    };
    struct instruction architecture[] = {
        STATEMENT(LOAD, NR), JUMP(EQUAL, CALL_GETPID, 1, 0), STATEMENT(RETURN, ALLOW),
        STATEMENT(LOAD, ARCH), JUMP(EQUAL, NATIVE_ARCH, 0, 1), STATEMENT(RETURN, ERRNO | 7), STATEMENT(RETURN, ERRNO | 8),
    };
    struct instruction length[] = {
        STATEMENT(LOAD, NR), JUMP(EQUAL, SYS_chdir, 1, 0), STATEMENT(RETURN, ALLOW),
        STATEMENT(LOAD_LENGTH, 0), STATEMENT(TAX, 0), STATEMENT(LOAD, NR), STATEMENT(0x00, 100), STATEMENT(0x3c, 0), STATEMENT(OR_K, ERRNO), STATEMENT(RETURN_A, 0),
    };
    number("argument", INSTALL(argument, 0));
    number("first", call3(SYS_close, 0x1234, 0, 0));
    number("high", INSTALL(high, 0));
    number("second high", call3(SYS_umask, 0, (word)(u64)0x4200000000ull, 0));
    number("architecture", INSTALL(architecture, 0));
    number("checked", pid());
    number("length", INSTALL(length, 0));
    number("divided", call3(SYS_chdir, (word)"/", 0, 0));
}

struct information {
    int signo, error, code;
#if __SIZEOF_POINTER__ == 8
    int padding;
#endif
    word address;
    int call;
    u32 arch;
};
#ifdef __aarch64__
enum { CONTEXT_RESULT = 184 };
#elif defined(__x86_64__)
enum { CONTEXT_RESULT = 144 };
extern void restorer(void);
__asm__(".globl restorer\nrestorer:\n mov $15, %eax\n syscall\n");
#else
enum { CONTEXT_RESULT = 64 };
extern void restorer(void);
__asm__(".globl restorer\nrestorer:\n mov $173, %eax\n int $0x80\n");
#endif

static volatile int caught;
static volatile struct information told;
static volatile word result_register;

static void quiet(int signal, struct information *information, void *context) {
    (void)signal, (void)information, (void)context;
}

static void handler(int signal, struct information *information, void *context) {
    caught = signal;
    told = *information;
    word *result = (word *)((char *)context + CONTEXT_RESULT);
    result_register = *result;
    *result = 1234;
}

static void installs(int signal, word flags, void (*function)(int, struct information *, void *)) {
#ifdef __aarch64__
    struct { void (*handler)(int, struct information *, void *); word flags, restorer, mask; } action = { function, 0x00000004 | flags, 0, 0 };
#else
    struct { void (*handler)(int, struct information *, void *); word flags; void (*restorer)(void); word mask[2]; } action = { function, 0x04000004 | flags, restorer, { 0, 0 } };
#endif
    call4(SYS_rt_sigaction, (word)signal, (word)&action, 0, 8);
}
static void catches(int signal) { installs(signal, 0, handler); }
// 何も書き換えない関数で受けて、中断した呼び出しをやり直す。
static void restarting(int signal) { installs(signal, 0x10000000, quiet); }

// TRAP の siginfo と、関数が受けるレジスタ。
static void traps(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    catches(SIGSYS);
    number("install", answers(CALL_GETPID, TRAP | 0x42, 0));
    number("result", pid());
    number("signal", caught);
    number("signo", told.signo);
    number("errno", told.error);
    number("code", told.code);
    number("call", told.call == CALL_GETPID);
    number("arch", told.arch == NATIVE_ARCH);
    number("address", within(told.address, pid));
    number("register", result_register == CALL_GETPID);
}

static void set_blocked(void) {
    word set = 1ull << (SIGSYS - 1);
    call4(SYS_rt_sigprocmask, 0, (word)&set, 0, 8);
    catches(SIGSYS);
    answers(CALL_GETPID, TRAP, 0);
    pid();
    number("survived", caught);
}
static void set_ignored(void) {
    struct { word handler, flags, restorer, mask[2]; } action = { 1, 0, 0, { 0, 0 } };
    call4(SYS_rt_sigaction, SIGSYS, (word)&action, 0, 8);
    answers(CALL_GETPID, TRAP, 0);
    pid();
    number("survived", 1);
}
static void set_uncaught(void) {
    answers(CALL_GETPID, TRAP, 0);
    pid();
    number("survived", 1);
}
static void kill_process(void) {
    answers(CALL_GETPID, KILL_PROCESS, 0);
    pid();
    number("survived", 1);
}
static void kill_thread(void) {
    answers(CALL_GETPID, KILL_THREAD, 0);
    pid();
    number("survived", 1);
}
static void kill_unknown(void) {
    catches(SIGSYS);
    answers(CALL_GETPID, 0x00120000, 0);
    pid();
    number("survived", 1);
}
static void kill_divided(void) {
    struct instruction filter[] = {
        STATEMENT(LOAD, NR), JUMP(EQUAL, CALL_GETPID, 1, 0), STATEMENT(RETURN, ALLOW),
        STATEMENT(0x01, 0), STATEMENT(0x3c, 0), STATEMENT(RETURN, ALLOW),
    };
    INSTALL(filter, 0);
    pid();
    number("survived", 1);
}
static void unanswered(void) {
    number("trace", answers(CALL_GETPID, TRACE | 1, 0));
    number("traced", pid());
    number("notify", answers(CALL_GETPPID, NOTIFY, 0));
    number("notified", call3(CALL_GETPPID, 0, 0, 0));
    number("log", answers(SYS_umask, LOGGED, 0));
    number("logged", call3(SYS_umask, 022, 0, 0) >= 0);
}

// 扱いごとの終わり方。
static void killing(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    forked(set_blocked);
    forked(set_ignored);
    forked(set_uncaught);
    forked(kill_process);
    forked(kill_thread);
    forked(kill_unknown);
    forked(kill_divided);
    forked(unanswered);
}

static void strict_by_prctl(void) {
    number("strict", prctl(SET_SECCOMP, 1, 0, 0, 0));
    number("write", 1);
    pid();
    number("survived", 1);
}
static void strict_by_call(void) {
    number("strict", seccomp(STRICT, 0, (void *)0));
    end(4);
}
static void strict_asked(void) {
    prctl(SET_SECCOMP, 1, 0, 0, 0);
    prctl(GET_SECCOMP, 0, 0, 0, 0);
    number("survived", 1);
}
static void strict_after_filter(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    answers(CALL_GETPID, ALLOW, 0);
    number("strict", seccomp(STRICT, 0, (void *)0));
    number("prctl strict", prctl(SET_SECCOMP, 1, 0, 0, 0));
    number("mode", prctl(GET_SECCOMP, 0, 0, 0, 0));
}
static int thread_link[2], thread_go[2];
static void send(int *pipe_) { call3(SYS_write, (word)pipe_[1], (word)"x", 1); }
static void receive(int *pipe_) {
    char byte;
    call3(SYS_read, (word)pipe_[0], (word)&byte, 1);
}
static void pipes(void) {
#ifdef __aarch64__
    call3(CALL_PIPE2, (word)thread_link, 0, 0);
    call3(CALL_PIPE2, (word)thread_go, 0, 0);
#else
    call3(CALL_PIPE, (word)thread_link, 0, 0);
    call3(CALL_PIPE, (word)thread_go, 0, 0);
#endif
}

// 子の TRAP で知った呼び出しの命令の番地を、濾過が読む番地と比べる。
static void pointer(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    pipes();
    sword child = fork_process();
    if (child == 0) {
        catches(SIGSYS);
        answers(CALL_GETPPID, TRAP, 0);
        parent_pid();
        word address = told.address;
        call3(SYS_write, (word)thread_link[1], (word)&address, sizeof address);
        end(0);
    }
    word address = 0;
    call3(SYS_read, (word)thread_link[0], (word)&address, sizeof address);
    waited(child);
    number("inside", within(address, parent_pid));
    struct instruction filter[] = {
        STATEMENT(LOAD, NR), JUMP(EQUAL, CALL_GETPPID, 1, 0), STATEMENT(RETURN, ALLOW),
        STATEMENT(LOAD, IP), JUMP(EQUAL, (u32)address, 0, 1), STATEMENT(RETURN, ERRNO | 5), STATEMENT(RETURN, ERRNO | 6),
    };
    number("pointer", INSTALL(filter, 0));
    number("counter", parent_pid());
}

// 関数から戻る呼び出し。i386 の rt_sigreturn は、厳しい縛りで行えない。
static void strict_caught(void) {
    pipes();
    sword child = fork_process();
    if (child == 0) {
        catches(SIGUSR1);
        prctl(SET_SECCOMP, 1, 0, 0, 0);
        send(thread_link);
        receive(thread_go);
        number("returned", caught);
        end(0);
    }
    receive(thread_link);
    struct { sword seconds, nanoseconds; } span = { 0, 50000000 };
    call3(CALL_NANOSLEEP, (word)&span, 0, 0);
    call3(CALL_KILL, (word)child, SIGUSR1, 0);
    call3(CALL_NANOSLEEP, (word)&span, 0, 0);
    send(thread_go);
    waited(child);
}

static void strict(void) {
    forked(strict_by_prctl);
    forked(strict_by_call);
    forked(strict_asked);
    forked(strict_after_filter);
    strict_caught();
}

static __attribute__((aligned(16))) char second_stack[16384];
static volatile int thread_job;

static void second(void) {
    if (thread_job == 1) answers(CALL_GETPPID, ERRNO | 3, 0);
    send(thread_link);
    receive(thread_go);
    sword answered = pid();
    number("second refused", answered < 0 ? answered : 0);
    number("second nnp", prctl(GET_NO_NEW_PRIVS, 0, 0, 0, 0));
    number("second mode", prctl(GET_SECCOMP, 0, 0, 0, 0));
    send(thread_link);
    receive(thread_go);
    if (thread_job == 2) {
        answers(SYS_umask, KILL_THREAD, 0);
        call3(SYS_umask, 0, 0, 0);
    }
    send(thread_link);
    end(0);
}

static sword spawn(void (*function)(void)) {
    sword result;
    const word flags = 0x100 | 0x200 | 0x400 | 0x800 | 0x10000 | 0x40000;
#ifdef __aarch64__
    register word x8 __asm__("x8") = CALL_CLONE;
    register word x0 __asm__("x0") = flags;
    register word x1 __asm__("x1") = (word)(second_stack + sizeof second_stack);
    register word x2 __asm__("x2") = 0;
    register word x3 __asm__("x3") = 0;
    register word x4 __asm__("x4") = 0;
    __asm__ volatile("svc #0\n cbnz x0, 1f\n blr %1\n1:" : "+r"(x0) : "r"(function), "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4) : "x30", "memory", "cc");
    result = (sword)x0;
#elif defined(__x86_64__)
    register word child_tid __asm__("r10") = 0;
    register word local __asm__("r8") = 0;
    __asm__ volatile("syscall\n test %%rax, %%rax\n jnz 1f\n call *%%rbx\n1:" : "=a"(result)
        : "0"((word)CALL_CLONE), "D"(flags), "S"(second_stack + sizeof second_stack), "d"(0), "b"(function), "r"(child_tid), "r"(local) : "rcx", "r11", "memory");
#else
    __asm__ volatile("int $0x80\n test %%eax, %%eax\n jnz 1f\n call *%%esi\n1:" : "=a"(result)
        : "0"((word)CALL_CLONE), "b"(flags), "c"(second_stack + sizeof second_stack), "d"(0), "S"(function), "D"(0) : "memory");
#endif
    return result;
}

// TSYNC: 重ねた濾過を他のスレッドにもそろえる。
static void synchronized(void) {
    pipes();
    thread_job = 2;
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    spawn(second);
    receive(thread_link);
    number("synchronize", answers(CALL_GETPID, ERRNO | 13, TSYNC));
    send(thread_go);
    receive(thread_link);
    send(thread_go);
    // KILL_THREAD は、呼んだスレッドだけを終わらせる。
    struct { sword seconds, nanoseconds; } span = { 0, 100000000 };
    call3(CALL_NANOSLEEP, (word)&span, 0, 0);
    number("alive", 1);
}

// TSYNC: 他のスレッドが別の濾過を持てば、そろえられない。
static void apart(void) {
    pipes();
    thread_job = 1;
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    sword thread = spawn(second);
    receive(thread_link);
    number("apart", answers(CALL_GETPID, ERRNO | 13, TSYNC) == thread);
    number("missing", answers(CALL_GETPID, ERRNO | 13, TSYNC | TSYNC_ESRCH));
    number("mode", prctl(GET_SECCOMP, 0, 0, 0, 0));
    send(thread_go);
    receive(thread_link);
}

static void threads(void) {
    forked(synchronized);
    forked(apart);
}

// 特権が無ければ、濾過を重ねるのに no_new_privs が要る。
static void unprivileged(void) {
    call3(SYS_setuid32, 1000, 0, 0);
    number("refused", answers(CALL_GETPID, ALLOW, 0));
    number("empty first", seccomp(FILTER, 0, &(struct program){ 0, (struct instruction *)0 }));
    number("strict", seccomp(ACTION_AVAIL, 0, &(u32){ ALLOW }));
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    number("allowed", answers(CALL_GETPID, ALLOW, 0));
}

// execve は、no_new_privs と濾過を残す。
static void executing(const char *path) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    answers(CALL_GETPID, ERRNO | 21, 0);
    const char *arguments[] = { path, "executed", 0 };
    call3(SYS_execve, (word)path, (word)arguments, 0);
    number("returned", 1);
}
// 追う側: SECCOMP_RET_TRACE の知らせと、追う側が替えた呼び出し。
#ifdef __aarch64__
enum { CALL_PTRACE = 117, CALL_DUP = 23, REGISTER_ARGUMENT = 0, REGISTER_RESULT = 0, REGISTER_NUMBER = -1 };
#elif defined(__x86_64__)
enum { CALL_PTRACE = 101, CALL_DUP = 32, REGISTER_ARGUMENT = 14, REGISTER_RESULT = 10, REGISTER_NUMBER = 15 };
#else
enum { CALL_PTRACE = 26, CALL_DUP = 41, REGISTER_ARGUMENT = 0, REGISTER_RESULT = 6, REGISTER_NUMBER = 11 };
#endif
enum { TRACE_ME = 0, CONTINUE = 7, SYSCALLS = 24, SET_OPTIONS = 0x4200, EVENT_MESSAGE = 0x4201, SIGNAL_INFORMATION = 0x4202, GET_REGSET = 0x4204, SET_REGSET = 0x4205, CALL_INFORMATION = 0x420e };
enum { PRSTATUS = 1, ARM_CALL = 0x404, OPTION_GOOD = 1, OPTION_SECCOMP = 0x80, OPTION_SUSPEND = 0x200000, SIGSTOP = 19 };

static sword ptrace(word request, sword thread, word address, word data) { return call4(CALL_PTRACE, request, (word)thread, address, data); }
static word registers[40];
struct range { void *base; word length; };
static void read_registers(sword child) {
    struct range range = { registers, sizeof registers };
    ptrace(GET_REGSET, child, PRSTATUS, (word)&range);
}
static void write_register(sword child, int at, word value) {
    struct range range = { registers, sizeof registers };
    ptrace(GET_REGSET, child, PRSTATUS, (word)&range);
    registers[at] = value;
    ptrace(SET_REGSET, child, PRSTATUS, (word)&range);
}
static void write_number(sword child, int value) {
#ifdef __aarch64__
    struct range range = { &value, sizeof value };
    ptrace(SET_REGSET, child, ARM_CALL, (word)&range);
#else
    write_register(child, REGISTER_NUMBER, (word)(sword)value);
#endif
}
static int stopped(sword child) {
    int status = -1;
    call4(CALL_WAIT4, (word)child, (word)&status, 0, 0);
    number("status", status);
    return status;
}
// `get_syscall_info` の中身。番地と引数の他の値は、命令の番地に依らないものだけを書く。
static void inform(sword child) {
    static u8 bytes[88];
    memset(bytes, 0, sizeof bytes);
    number("information", ptrace(CALL_INFORMATION, child, sizeof bytes, (word)bytes));
    number("op", bytes[0]);
    if (bytes[0] == 3 || bytes[0] == 1) {
        number("call", *(u64 *)(bytes + 24) == CALL_GETPPID);
        number("argument", (sword)*(u64 *)(bytes + 32));
    }
    if (bytes[0] == 3) number("data", *(u32 *)(bytes + 80));
    // (`getppid` の答えは追う側の番号で、走らせるたびに替わる)
    if (bytes[0] == 2) {
        sword value = (sword)*(u64 *)(bytes + 24);
        int tracer = value == call3(CALL_GETPID, 0, 0, 0);
        number("tracer", tracer);
        if (!tracer) number("value", value);
    }
}
static void event(sword child) {
    word message = 0;
    number("message got", ptrace(EVENT_MESSAGE, child, 0, (word)&message));
    number("message", (sword)message);
    // (siginfo は 128 バイト)
    static union { struct information information; u8 bytes[128]; } got;
    memset(&got, 0, sizeof got);
    ptrace(SIGNAL_INFORMATION, child, 0, (word)&got);
    number("signo", got.information.signo);
    number("code", got.information.code);
}
static void trace_me(void) {
    ptrace(TRACE_ME, 0, 0, 0);
    call3(CALL_KILL, (word)pid(), SIGSTOP, 0);
}

static void child_of_traced(void) {
    trace_me();
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    struct instruction filter[] = {
        STATEMENT(LOAD, NR),
        JUMP(EQUAL, CALL_GETPPID, 0, 1), STATEMENT(RETURN, TRACE | 23),
        JUMP(EQUAL, CALL_DUP, 0, 1), STATEMENT(RETURN, TRACE | 22),
        JUMP(EQUAL, SYS_close, 0, 1), STATEMENT(RETURN, TRACE | 21),
        JUMP(EQUAL, SYS_umask, 0, 1), STATEMENT(RETURN, ERRNO | 5),
        STATEMENT(RETURN, ALLOW),
    };
    number("install", INSTALL(filter, 0));
    number("continued", call3(CALL_GETPPID, 55, 0, 0) > 0);
    number("rewritten argument", call3(CALL_DUP, 100, 0, 0) >= 0);
    number("skipped with value", call3(CALL_GETPPID, 55, 0, 0));
    number("skipped", call3(CALL_GETPPID, 55, 0, 0));
    number("into refused", call3(CALL_GETPPID, 55, 0, 0));
    number("into traced", call3(CALL_GETPPID, 55, 0, 0));
    number("stepped", call3(CALL_GETPPID, 55, 0, 0) > 0);
    number("by calls", call3(CALL_GETPPID, 55, 0, 0) > 0);
    number("unasked", call3(CALL_GETPPID, 55, 0, 0));
}

static void traced(void) {
    sword child = fork_process();
    if (child == 0) {
        child_of_traced();
        leave(0);
    }
    stopped(child);
    number("unknown option", ptrace(SET_OPTIONS, child, 0, 0x400000));
    number("options", ptrace(SET_OPTIONS, child, 0, OPTION_SECCOMP | OPTION_GOOD));
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    event(child);
    inform(child);
    read_registers(child);
    number("result register", registers[REGISTER_RESULT] == (word)-38);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    write_register(child, REGISTER_ARGUMENT, 0);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    write_number(child, -1);
    write_register(child, REGISTER_RESULT, (word)-5);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    write_number(child, -1);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    write_number(child, SYS_umask);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    write_number(child, SYS_close);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    // 呼び出しの停止では、入り、seccomp の知らせ、出の順に止まる。
    ptrace(SYSCALLS, child, 0, 0);
    for (int i = 0; i < 8; i++) {
        int status = stopped(child);
        if ((status & 0xff) != 0x7f) return;
        inform(child);
        if (status >> 16 == 7) {
            ptrace(SYSCALLS, child, 0, 0);
            stopped(child);
            inform(child);
            break;
        }
        ptrace(SYSCALLS, child, 0, 0);
    }
    number("options", ptrace(SET_OPTIONS, child, 0, 0));
    ptrace(CONTINUE, child, 0, 0);
    for (int i = 0; i < 4 && (stopped(child) & 0xff) == 0x7f; i++) ptrace(CONTINUE, child, 0, 0);
}

static void child_of_trapped(void) {
    trace_me();
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    answers(CALL_GETPID, TRAP, 0);
    number("trapped", call3(CALL_GETPID, 55, 0, 0));
}

static void child_of_suspended(void) {
    trace_me();
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    answers(SYS_umask, ERRNO | 5, 0);
    number("refused", call3(SYS_umask, 022, 0, 0));
    call3(CALL_KILL, (word)call3(CALL_GETPID, 0, 0, 0), SIGSTOP, 0);
    number("suspended", call3(SYS_umask, 022, 0, 0) >= 0);
    call3(CALL_KILL, (word)call3(CALL_GETPID, 0, 0, 0), SIGSTOP, 0);
    number("resumed", call3(SYS_umask, 022, 0, 0));
}

static void confined_tracer(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    struct instruction allow[] = { STATEMENT(RETURN, ALLOW) };
    INSTALL(allow, 0);
    sword child = fork_process();
    if (child == 0) {
        trace_me();
        leave(0);
    }
    stopped(child);
    number("suspend by confined", ptrace(SET_OPTIONS, child, 0, OPTION_SUSPEND));
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
}

// 追う側から見た TRAP と、seccomp を止める旗。
static void suspended(void) {
    sword child = fork_process();
    if (child == 0) {
        child_of_trapped();
        leave(0);
    }
    stopped(child);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    read_registers(child);
    number("result register", (sword)registers[REGISTER_RESULT]);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    child = fork_process();
    if (child == 0) {
        child_of_suspended();
        leave(0);
    }
    stopped(child);
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    number("suspend", ptrace(SET_OPTIONS, child, 0, OPTION_SUSPEND));
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    number("again", ptrace(SET_OPTIONS, child, 0, 0));
    ptrace(CONTINUE, child, 0, 0);
    stopped(child);
    forked(confined_tracer);
}

// 見張るプロセス: SECCOMP_RET_USER_NOTIF の知らせと答え。
#ifdef __aarch64__
enum { CALL_IOCTL = 29, CALL_PPOLL = 73, CALL_UMASK = 166, CALL_PIPE_FLAGS = 59 };
#elif defined(__x86_64__)
enum { CALL_IOCTL = 16, CALL_PPOLL = 271, CALL_UMASK = 95, CALL_PIPE_FLAGS = 293 };
#else
enum { CALL_IOCTL = 54, CALL_PPOLL = 309, CALL_UMASK = 60, CALL_PIPE_FLAGS = 331 };
#endif
#define RECEIVE 0xc0502100u
#define SEND 0xc0182101u
#define VALID 0x40082102u
#define SET_FLAGS 0x40082104u
#define ADD 0x40182103u
enum { CONTINUES = 1, SET_NUMBER = 1, REPLY_NUMBER = 2, CLONE_FILES_FLAG = 0x400, RESTARTS = 0x10000000 };

struct notice { u64 id; u32 thread, flags; u32 number, architecture; u64 pointer, arguments[6]; };
struct reply { u64 id; u64 value; u32 error, flags; };
struct addition { u64 id; u32 flags, source, at, number_flags; };
struct polled { int fd; short events, ready; };

static sword ioctl(sword fd, u32 command, void *argument) { return call3(CALL_IOCTL, (word)fd, command, (word)argument); }
// 待たずに尋ねる。
static int ready(sword fd) {
    struct polled polled = { (int)fd, 1 | 4, 0 };
    word wait[2] = { 0, 0 };
    call5(CALL_PPOLL, (word)&polled, 1, (word)wait, 0, 8);
    return polled.ready;
}
static void wait_readable(sword fd) {
    struct polled polled = { (int)fd, 1, 0 };
    call5(CALL_PPOLL, (word)&polled, 1, 0, 0, 8);
}
static struct notice received;
static sword receive_notice(sword listener) {
    memset(&received, 0, sizeof received);
    return ioctl(listener, RECEIVE, &received);
}
static sword send_reply(sword listener, u64 id, sword value, int error, u32 flags) {
    struct reply reply = { id, (u64)value, (u32)error, flags };
    return ioctl(listener, SEND, &reply);
}
static sword valid(sword listener, u64 id) { return ioctl(listener, VALID, &id); }
static void shown(sword listener, sword child) {
    number("received", receive_notice(listener));
    number("thread", received.thread == (u32)child);
    number("flags", received.flags);
    number("call", received.number == CALL_GETPPID ? 1 : received.number == CALL_UMASK ? 2 : 0);
    number("arch", received.architecture == NATIVE_ARCH);
    number("argument", (sword)received.arguments[0]);
}

static sword listen_for(word flags) {
    struct instruction filter[] = {
        STATEMENT(LOAD, NR),
        JUMP(EQUAL, CALL_GETPPID, 1, 0), JUMP(EQUAL, CALL_UMASK, 0, 1), STATEMENT(RETURN, NOTIFY),
        STATEMENT(RETURN, ALLOW),
    };
    return INSTALL(filter, NEW_LISTENER | flags);
}

static void reads(sword fd) {
    char bytes[4] = { 0, 0, 0, 0 };
    number("read", call3(SYS_read, (word)fd, (word)bytes, 3));
    put(bytes, 3);
    put("\n", 1);
}

static int from_parent[2];
// 子が次に呼んで待つまで、子の出力を待ってから結果を書く。
static void after(sword listener, const char *name, sword result) {
    wait_readable(listener);
    number(name, result);
}

static void child_of_notified(sword listener) {
    call3(SYS_close, (word)listener, 0, 0);
    number("value", call3(CALL_GETPPID, 55, 0, 0));
    number("error", call3(CALL_GETPPID, 55, 0, 0));
    number("continued", call3(CALL_GETPPID, 55, 0, 0) > 0);
    sword added = call3(CALL_UMASK, 22, 0, 0);
    number("added", added >= 0);
    reads(added);
    number("placed", call3(CALL_UMASK, 22, 0, 0));
    reads(100);
    number("cloexec", call3(SYS_fcntl, 100, 1, 0));
    catches(SIGUSR1);
    number("interrupted", call3(CALL_GETPPID, 55, 0, 0));
    restarting(SIGUSR1);
    number("restarted", call3(CALL_GETPPID, 55, 0, 0));
    call3(CALL_GETPPID, 55, 0, 0);
}

static void errors_of_listener(sword listener) {
    memset(&received, 0, sizeof received);
    received.flags = 1;
    number("not zero", ioctl(listener, RECEIVE, &received));
    number("receive nowhere", ioctl(listener, RECEIVE, (void *)0));
    number("unknown command", ioctl(listener, 0x2199, (void *)0));
    number("send unknown", send_reply(listener, 5, 0, 0, 0));
    number("send flags", send_reply(listener, 5, 0, 0, 2));
    number("continue with value", send_reply(listener, 5, 1, 0, CONTINUES));
    number("send nowhere", ioctl(listener, SEND, (void *)0));
    number("valid unknown", valid(listener, 5));
    number("set flags unknown", ioctl(listener, SET_FLAGS, (void *)2));
    number("set flags", ioctl(listener, SET_FLAGS, (void *)1));
    number("set flags back", ioctl(listener, SET_FLAGS, (void *)0));
    number("read", call3(SYS_read, (word)listener, (word)&received, 8));
}

static void notified(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    sword listener = listen_for(0);
    number("listener", listener);
    number("close on exec", call3(SYS_fcntl, (word)listener, 1, 0));
    number("second listener", listen_for(0));
    number("without listener", answers(CALL_KILL + 400, ERRNO | 1, 0));
    number("ready", ready(listener));
    errors_of_listener(listener);
    call3(CALL_PIPE_FLAGS, (word)from_parent, 0, 0);
    call3(SYS_write, (word)from_parent[1], (word)"abcdef", 6);
    sword child = fork_process();
    if (child == 0) {
        child_of_notified(listener);
        leave(0);
    }
    // 値、errno、そのまま行う。
    wait_readable(listener);
    number("ready", ready(listener));
    shown(listener, child);
    number("ready", ready(listener));
    number("valid", valid(listener, received.id));
    after(listener, "sent", send_reply(listener, received.id, 1234, 0, 0));
    shown(listener, child);
    after(listener, "sent", send_reply(listener, received.id, 0, -13, 0));
    shown(listener, child);
    after(listener, "sent", send_reply(listener, received.id, 0, 0, CONTINUES));
    // 記述子を置いて、その番号を答えにする。
    shown(listener, child);
    struct addition addition = { received.id, REPLY_NUMBER, (u32)from_parent[0], 0, 0 };
    number("add bad source", ioctl(listener, ADD, &(struct addition){ received.id, 0, 999, 0, 0 }));
    number("add bad flags", ioctl(listener, ADD, &(struct addition){ received.id, 8, (u32)from_parent[0], 0, 0 }));
    number("add number without flag", ioctl(listener, ADD, &(struct addition){ received.id, 0, (u32)from_parent[0], 7, 0 }));
    number("add unknown", ioctl(listener, ADD, &(struct addition){ received.id + 1000, 0, (u32)from_parent[0], 0, 0 }));
    number("add short", ioctl(listener, 0x40102103u, &addition));
    after(listener, "added", ioctl(listener, ADD, &addition) >= 0);
    // 番号を指して置いてから答える。
    shown(listener, child);
    struct addition placed = { received.id, SET_NUMBER, (u32)from_parent[0], 100, 02000000 };
    number("placed", ioctl(listener, ADD, &placed));
    after(listener, "sent", send_reply(listener, received.id, 100, 0, 0));
    // シグナルで中断すると知らせは消える。
    shown(listener, child);
    call3(CALL_KILL, (word)child, SIGUSR1, 0);
    u64 interrupted = received.id;
    // 子がもう一度呼ぶ (SA_RESTART では同じ呼び出しを尋ね直す)。
    shown(listener, child);
    number("gone", valid(listener, interrupted));
    number("send gone", send_reply(listener, interrupted, 1, 0, 0));
    call3(CALL_KILL, (word)child, SIGUSR1, 0);
    shown(listener, child);
    after(listener, "sent", send_reply(listener, received.id, 7, 0, 0));
    // 終わらせると知らせは消える。
    shown(listener, child);
    call3(CALL_KILL, (word)child, SIGKILL, 0);
    waited(child);
    number("killed", valid(listener, received.id));
    number("ready", ready(listener));
    // 閉じると ENOSYS。
    call3(SYS_close, (word)listener, 0, 0);
    number("closed", call3(CALL_GETPPID, 55, 0, 0));
}

// 濾過を持つスレッドが居なくなると切れる。
static volatile sword thread_listener;
static void listening_thread(void) {
    prctl(SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    thread_listener = listen_for(0);
    send(thread_link);
    call3(CALL_GETPPID, 55, 0, 0);
    end(0);
}
static void orphaned(void) {
    pipes();
    sword thread = spawn(listening_thread);
    receive(thread_link);
    sword listener = thread_listener;
    wait_readable(listener);
    shown(listener, thread);
    sword sent = send_reply(listener, received.id, 0, 0, 0);
    struct { sword seconds, nanoseconds; } span = { 0, 100000000 };
    call3(CALL_NANOSLEEP, (word)&span, 0, 0);
    number("sent", sent);
    number("ready", ready(listener));
    number("received", receive_notice(listener));
    call3(SYS_close, (word)listener, 0, 0);
}

static void executed(void) {
    number("refused", pid());
    lines();
}

int start(word *stack) {
    const char *path = (const char *)stack[1];
    const char *scene = stack[0] > 1 ? (const char *)stack[2] : "";
    if (same(scene, "executing")) executing(path);
    static const struct { const char *name; void (*run)(void); } scenes[] = {
        { "queries", queries }, { "errors", errors }, { "data", data }, { "traps", traps }, { "pointer", pointer }, { "killing", killing },
        { "strict", strict }, { "threads", threads }, { "unprivileged", unprivileged }, { "executed", executed }, { "traced", traced }, { "suspended", suspended }, { "notified", notified }, { "orphaned", orphaned },
    };
    for (word i = 0; i < sizeof scenes / sizeof *scenes; i++) {
        if (same(scene, scenes[i].name)) scenes[i].run();
    }
    return 0;
}
