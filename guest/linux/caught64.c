// x86-64 のシグナルを関数で受ける場面を引数の名前で一つ動かし、番地に依らない事実を書く。
#include "linux.h"

enum { CALL_ARCH_PRCTL = 158, CALL_READ_MAPS = 0, CALL_PIPE = 22, CALL_CLOSE = 3, CALL_PAUSE = 34, CALL_FORK = 57, CALL_WAIT4 = 61, CALL_SIGRETURN = 15 };
enum { SIGILL = 4, SIGTRAP = 5, SIGBUS = 7, SIGFPE = 8, SIGSEGV = 11, SIGPIPE = 13, CHLD = 17, SIG_USR = 10 };
enum { SA_SIGINFO = 4, SA_RESTORER = 0x04000000, SA_ONSTACK = 0x08000000, SA_NODEFER = 0x40000000, SA_RESTART = 0x10000000 };
#define SA_RESETHAND 0x80000000u

struct action { word handler, flags, restorer, mask; };
struct context {
    word r8, r9, r10, r11, r12, r13, r14, r15, di, si, bp, bx, dx, ax, cx, sp, ip, flags;
    unsigned short cs, gs, fs, ss;
    word error, trap, old_mask, cr2;
    u8 *math;
    word reserved[8];
};
struct user_context { word flags, link; word stack_sp; int stack_flags, padding; word stack_size; struct context machine; word mask; };
struct info { int number, error, code, padding; word first; u32 second, third; };

__asm__(".globl restore\nrestore:\n mov $15, %eax\n syscall\n");
void restore(void);

static void line(const char *name, word value) { hex(name, value); }

static void act(int signal, word handler, word flags, word mask) {
    struct action new = {handler, flags | SA_RESTORER, (word)restore, mask};
    if (call4(SYS_rt_sigaction, (word)signal, (word)&new, 0, 8)) leave(101);
}

static word blocked(void) {
    word set = 0;
    if (call4(SYS_rt_sigprocmask, 0, 0, (word)&set, 8)) leave(102);
    return set;
}

static word action_handler(int signal) {
    struct action old;
    if (call4(SYS_rt_sigaction, (word)signal, 0, (word)&old, 8)) leave(103);
    return old.handler;
}

// 例外の後に続ける番地と、書けるようにするページ。
static volatile word resume_at;
static volatile word fault_page;

static void report(int signal, struct info *info, struct user_context *user) {
    line("signal", (word)signal);
    line("number", (word)info->number);
    line("code", (word)info->code);
    line("trap", user->machine.trap);
    line("error", user->machine.error);
    line("flags", user->machine.flags & 0x10400);
    line("selectors", (word)user->machine.cs | (word)user->machine.ss << 16 | (word)user->machine.gs << 32 | (word)user->machine.fs << 48);
    line("blocked", blocked());
    line("before", user->mask);
    line("aligned", ((word)__builtin_frame_address(0) + 8) % 16);
    line("context behind", (word)info - (word)user);
}

static void on_fault(int signal, struct info *info, struct user_context *user) {
    report(signal, info, user);
    line("address is cr2", info->first == user->machine.cr2);
    line("address offset", signal == SIGSEGV ? info->first - fault_page : 0);
    if (signal == SIGSEGV && fault_page && call3(SYS_mprotect, fault_page, 4096, 3)) leave(104);
    if (resume_at) user->machine.ip = resume_at;
}

static void segmentation(void) {
    act(SIGSEGV, (word)on_fault, SA_SIGINFO, 1u << (SIG_USR - 1));
    fault_page = 0;
    resume_at = 0;
    word page = map(0, 4096, 0, 0x22, (word)-1);
    fault_page = page;
    *(volatile int *)(page + 8) = 42;
    line("written", (word)*(volatile int *)(page + 8));
    if (call3(SYS_mprotect, page, 4096, 1)) leave(105);
    line("read", (word)*(volatile int *)(page + 8));
    *(volatile int *)(page + 12) = 7;
    line("after", (word)*(volatile int *)(page + 12));
    line("blocked", blocked());
}

// カーネルの番地と、正準でない番地と、正準でないスタックの番地。
static void outside(void) {
    act(SIGSEGV, (word)on_fault, SA_SIGINFO, 0);
    act(SIGBUS, (word)on_fault, SA_SIGINFO, 0);
    fault_page = 0;
    __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n mov $0xffff800000000000, %%rax\n mov (%%rax), %%rax\n1:\n" : "=m"(resume_at) : : "rax", "memory");
    line("after kernel", 1);
    __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n mov $0x8000000000000000, %%rax\n mov (%%rax), %%rax\n1:\n" : "=m"(resume_at) : : "rax", "memory");
    line("after non canonical", 1);
    __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n push %%rbp\n mov $0x8000000000000000, %%rbp\n mov (%%rbp), %%rax\n1:\n pop %%rbp\n" : "=m"(resume_at) : : "rax", "memory");
    line("after stack", 1);
}

static void arithmetic(void) {
    act(SIGFPE, (word)on_fault, SA_SIGINFO, 0);
    act(SIGILL, (word)on_fault, SA_SIGINFO, 0);
    act(SIGTRAP, (word)on_fault, SA_SIGINFO, 0);
    fault_page = 0;
    word result = 0;
    // 0 で割る: 命令の次の番地へ移る。
    __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n xor %%edx, %%edx\n mov $1, %%eax\n xor %%ecx, %%ecx\n div %%ecx\n1:\n" : "=m"(resume_at) : : "rax", "rcx", "rdx", "memory");
    line("after divide", 1);
    __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n ud2\n1:\n" : "=m"(resume_at) : : "rax", "memory");
    line("after undefined", 1);
    resume_at = 0;
    __asm__ volatile("int3\n mov $5, %0\n" : "=r"(result) : : "memory");
    line("after breakpoint", result);
    // SSE の 0 での割り算を隠さない。
    u32 control = 0x1D80;
    float zero = 0, one = 1;
    __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n ldmxcsr %1\n movss %3, %%xmm0\n divss %2, %%xmm0\n1:\n" : "=m"(resume_at) : "m"(control), "m"(zero), "m"(one) : "rax", "xmm0", "memory");
    line("after vector divide", 1);
    // x87 の 0 での割り算を隠さない。
    unsigned short x87 = 0x037B;
    __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n fninit\n fldcw %1\n fld1\n fldz\n fdivrp\n fwait\n1:\n fninit\n" : "=m"(resume_at) : "m"(x87) : "rax", "memory");
    line("after x87 divide", 1);
}

// 関数が x87 と SSE を使っても、戻れば元のまま。sigcontext と像を書き替えた値は、戻った先のもの。
static void on_plain(int signal, void *info, struct user_context *user) {
    u32 vector = 0;
    unsigned short control = 0;
    __asm__ volatile("stmxcsr %0\n fnstcw %1\n" : "=m"(vector), "=m"(control));
    line("entry mxcsr", vector);
    line("entry control", control);
    control = 0x0C7F;
    __asm__ volatile("fninit\n fldcw %0\n fldz\n pxor %%xmm1, %%xmm1\n pxor %%xmm15, %%xmm15\n" : : "m"(control) : "xmm1", "xmm15");
    line("plain", (word)signal);
    line("plain ax", user->machine.ax);
    line("plain blocked", blocked());
    // 像の XMM2 (160 バイトからの 16 バイトずつ) を書き替える。
    u32 *second = (u32 *)(user->machine.math + 160 + 2 * 16);
    second[0] = 0x5151;
    user->machine.r12 = 0x1234;
    user->machine.ip += 2;
    (void)info;
}

static void state(void) {
    act(SIGILL, (word)on_plain, 0, 1u << (SIG_USR - 1));
    unsigned short control = 0x027F, after = 0;
    u32 status = 0x1F80, mxcsr = 0;
    double value = 0, kept = 2.5;
    u32 vector[4] = {1, 2, 3, 4}, back[4] = {0}, high[4] = {0}, changed[4] = {0};
    word r12 = 0;
    __asm__ volatile("fninit\n fldcw %[control]\n fldl %[kept]\n ldmxcsr %[status]\n movups %[vector], %%xmm1\n movups %[vector], %%xmm15\n movups %[vector], %%xmm2\n mov $77, %%eax\n xor %%r12d, %%r12d\n ud2\n"
                     " fnstcw %[after]\n fstpl %[value]\n stmxcsr %[mxcsr]\n movups %%xmm1, %[back]\n movups %%xmm15, %[high]\n movups %%xmm2, %[changed]\n mov %%r12, %[r12]\n"
                     : [after] "=m"(after), [value] "=m"(value), [mxcsr] "=m"(mxcsr), [back] "=m"(back), [high] "=m"(high), [changed] "=m"(changed), [r12] "=m"(r12)
                     : [control] "m"(control), [kept] "m"(kept), [status] "m"(status), [vector] "m"(vector)
                     : "rax", "r12", "xmm1", "xmm2", "xmm15", "memory");
    line("control", after);
    line("mxcsr", mxcsr);
    line("value", (word)(value * 2));
    line("vector", back[0] + back[1] * 10 + back[2] * 100 + back[3] * 1000);
    line("high", high[0] + high[1] * 10 + high[2] * 100 + high[3] * 1000);
    line("changed", changed[0]);
    line("r12", r12);
    line("blocked", blocked());
}

// レッドゾーンはシグナルの枠に壊されない。
static void on_skip(int signal, struct info *info, struct user_context *user) {
    (void)info;
    line("skipped", (word)signal);
    user->machine.ip += 2;
}

static void redzone(void) {
    act(SIGILL, (word)on_skip, SA_SIGINFO, 0);
    word low = 0, high = 0;
    __asm__ volatile("movq $11, -128(%%rsp)\n movq $22, -8(%%rsp)\n ud2\n mov -128(%%rsp), %0\n mov -8(%%rsp), %1\n" : "=r"(low), "=r"(high) : : "memory");
    line("low", low);
    line("high", high);
}

static char alternate[16384] __attribute__((aligned(16)));
static volatile int depth;

struct stack { word start; int flags; word size; };

static void on_nested(int signal, struct info *info, struct user_context *user) {
    int here;
    line("depth", (word)depth);
    line("on alternate", (word)&here >= (word)alternate && (word)&here < (word)alternate + sizeof alternate);
    line("saved flags", (word)user->stack_flags);
    line("saved size", user->stack_size);
    struct stack current = {0, 0, 0};
    call3(SYS_sigaltstack, 0, (word)&current, 0);
    line("state", (word)current.flags);
    line("blocked", blocked());
    line("handler", action_handler(signal) != 0);
    if (depth++ == 0) __asm__ volatile("ud2\n");
    (void)info;
    user->machine.ip += 2;
}

static void nested(void) {
    struct stack new = {(word)alternate, 0, sizeof alternate};
    if (call3(SYS_sigaltstack, (word)&new, 0, 0)) leave(106);
    act(SIGILL, (word)on_nested, SA_SIGINFO | SA_ONSTACK | SA_NODEFER, 0);
    __asm__ volatile("ud2\n");
    line("back", (word)depth);
    // 一度だけの動作は、配るときに既定へ戻る。
    depth = 1;
    act(SIGILL, (word)on_nested, SA_SIGINFO | SA_ONSTACK | SA_RESETHAND, 0);
    __asm__ volatile("ud2\n");
    line("handler", action_handler(SIGILL));
}

static void on_pipe(int signal, struct info *info, struct user_context *user) {
    line("pipe", (word)signal);
    line("code", (word)info->code);
    line("sender is me", (word)(u32)info->first == (word)call3(SYS_getpid, 0, 0, 0));
    line("answer", user->machine.ax);
}

static void pipe(void) {
    act(SIGPIPE, (word)on_pipe, SA_SIGINFO, 0);
    int ends[2];
    if (call3(CALL_PIPE, (word)ends, 0, 0)) leave(107);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    line("written", (word)call3(SYS_write, (word)ends[1], (word)"x", 1));
}

// 枠を置けないスタックでは SIGSEGV で終わる。
static void overflow(void) {
    act(SIGILL, (word)on_nested, SA_SIGINFO, 0);
    text("overflow\n");
    __asm__ volatile("mov $16, %rsp\n ud2\n");
}

// 戻る関数の無い動作は SIGSEGV で終わる。
static void bare(void) {
    struct action new = {(word)on_skip, SA_SIGINFO, 0, 0};
    if (call4(SYS_rt_sigaction, SIGILL, (word)&new, 0, 8)) leave(101);
    text("bare\n");
    __asm__ volatile("ud2\n");
}

// 戻れない枠は SIGSEGV。
static void broken(void) {
    text("broken\n");
    __asm__ volatile("mov $16, %rsp\n mov $15, %eax\n syscall\n");
}

static volatile int children;
static int ends[2];

struct timespec { sword seconds, nanos; };

static void sleep_for(sword millis) {
    struct timespec wanted = {millis / 1000, millis % 1000 * 1000000};
    call3(SYS_nanosleep, (word)&wanted, 0, 0);
}

static void on_child(int signal, struct info *info, struct user_context *user) {
    (void)user;
    children++;
    line("child signal", (word)signal);
    line("child code", (word)info->code);
    line("child status", info->second);
    line("child blocked", blocked());
}

// `millis` 眠ってから、`say` ならパイプへ 1 バイト書いて、`code` で終わる子。
static sword child(sword millis, int code, int say) {
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        sleep_for(millis);
        if (say) {
            call3(SYS_write, (word)ends[1], (word)"x", 1);
            // 親が読んだ値を書き終えてから終わる (シグナルが行の途中に入らない)。
            sleep_for(100);
        }
        leave(code);
    }
    return pid;
}

static void reap(sword pid) {
    int status = -1;
    sword got = call4(CALL_WAIT4, (word)pid, (word)&status, 0, 0);
    line("reaped", got == pid);
    line("how", (word)status);
}

static void ended(void) {
    act(CHLD, (word)on_child, SA_SIGINFO | SA_RESTART, 0);
    reap(child(20, 3, 0));
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) __asm__ volatile("ud2\n");
    reap(pid);
    line("handled", (word)children);
}

static void interrupted(void) {
    if (call3(CALL_PIPE, (word)ends, 0, 0)) leave(108);
    char byte;
    act(CHLD, (word)on_child, SA_SIGINFO, 0);
    sword first = child(100, 0, 0);
    line("read", (word)call3(SYS_read, (word)ends[0], (word)&byte, 1));
    reap(first);
    act(CHLD, (word)on_child, SA_SIGINFO | SA_RESTART, 0);
    first = child(100, 0, 0);
    sword second = child(300, 0, 1);
    line("restarted read", (word)call3(SYS_read, (word)ends[0], (word)&byte, 1));
    reap(first);
    reap(second);
    first = child(100, 0, 0);
    struct timespec wanted = {2, 0}, left = {-1, -1};
    line("sleep", (word)call3(SYS_nanosleep, (word)&wanted, (word)&left, 0));
    line("left", left.seconds == 1 && left.nanos > 0);
    reap(first);
    first = child(100, 0, 0);
    struct { int fd; short events, returned; } watched = {ends[0], 1, 99};
    line("poll", (word)call3(SYS_poll, (word)&watched, 1, (word)-1));
    line("returned", (word)watched.returned);
    reap(first);
}

// kill・tkill・tgkill が運ぶ siginfo と、止めている間に残るシグナル。
enum { CALL_KILL = 62, CALL_TKILL = 200, CALL_TGKILL = 234, CALL_SIGPENDING = 127, CALL_SIGSUSPEND = 130, CALL_EXIT = 60, CALL_CLONE = 56, CALL_FUTEX = 202, CALL_ROBUST = 273 };
enum { CALL_ALARM = 37, CALL_SETITIMER = 38, CALL_GETITIMER = 36, CALL_TIMER_CREATE = 222, CALL_TIMER_SETTIME = 223, CALL_TIMER_GETTIME = 224, CALL_TIMER_OVERRUN = 225, CALL_TIMER_DELETE = 226 };

static void on_sent(int signal, struct info *info, struct user_context *user) {
    (void)user;
    line("got", (word)signal);
    line("code", (word)info->code);
    line("from me", (word)(u32)info->first == (word)call3(SYS_getpid, 0, 0, 0));
    line("from user", (u32)(info->first >> 32) == (u32)call3(SYS_getuid, 0, 0, 0));
}

static void sent(void) {
    word self = (word)call3(SYS_getpid, 0, 0, 0);
    act(SIG_USR, (word)on_sent, SA_SIGINFO, 0);
    act(35, (word)on_sent, SA_SIGINFO, 0);
    line("self", (word)call3(CALL_KILL, self, SIG_USR, 0));
    line("thread", (word)call3(CALL_TKILL, self, SIG_USR, 0));
    line("group", (word)call3(CALL_TGKILL, self, self, SIG_USR));
    line("nobody", (word)call3(CALL_KILL, 999999, 0, 0));
    line("bad", (word)call3(CALL_KILL, self, 65, 0));
    word set = 1ull << (SIG_USR - 1) | 1ull << 34, waiting = 0;
    call4(SYS_rt_sigprocmask, 0, (word)&set, 0, 8);
    call3(CALL_KILL, self, 35, 0);
    call3(CALL_KILL, self, SIG_USR, 0);
    call3(CALL_TKILL, self, SIG_USR, 0);
    call3(CALL_KILL, self, 35, 0);
    call3(CALL_SIGPENDING, (word)&waiting, 8, 0);
    line("pending", waiting);
    call4(SYS_rt_sigprocmask, 1, (word)&set, 0, 8);
    // 止めた所で待ち、子の知らせで起きる。
    act(CHLD, (word)on_child, SA_SIGINFO, 0);
    set = 1ull << (CHLD - 1);
    call4(SYS_rt_sigprocmask, 0, (word)&set, 0, 8);
    sword pid = child(50, 0, 0);
    word none = 0;
    line("suspended", (word)call3(CALL_SIGSUSPEND, (word)&none, 8, 0));
    line("blocked", blocked());
    reap(pid);
}

// スレッド。
enum { THREAD_FLAGS = 0x3D0F00, WAIT = 0, WAKE = 1, WAIT_BITSET = 9, WAKE_BITSET = 10, OWN = 128, REAL = 256, DIED = 0x40000000, WAITERS = 0x80000000u };

long spawn(word flags, void *top, u32 *parent_id, void *local, u32 *child_id, int (*run)(void));
__asm__(".globl spawn\nspawn:\n sub $8, %rsi\n mov %r9, (%rsi)\n mov %r8, %r10\n mov %rcx, %r8\n mov $56, %eax\n syscall\n"
        " test %rax, %rax\n jnz 1f\n xor %ebp, %ebp\n pop %rax\n call *%rax\n mov %eax, %edi\n mov $60, %eax\n syscall\n1:\n ret\n");

static char stacks[2][16384] __attribute__((aligned(16)));
struct local { struct local *self; word value; };
static struct local main_local, thread_local_;
static volatile u32 thread_word, seen_parent, seen_number, seen_value, shared_value;

static sword futex(volatile u32 *at, word op, word value, struct timespec *time, word bits) {
    return call6(CALL_FUTEX, (word)at, op, value, (word)time, 0, bits);
}

static word own_number(void) { return (word)call3(SYS_gettid, 0, 0, 0); }

static word local_value(void) {
    struct local *self;
    __asm__ volatile("mov %%fs:0, %0" : "=r"(self));
    return self->value;
}

static void join_thread(void) {
    u32 number;
    while ((number = thread_word)) futex(&thread_word, WAIT, number, 0, 0);
}

static sword start_thread(int (*run)(void)) {
    thread_local_.self = &thread_local_;
    thread_local_.value = 22;
    return spawn(THREAD_FLAGS, stacks[0] + sizeof stacks[0], (u32 *)&thread_word, &thread_local_, (u32 *)&thread_word, run);
}

static int report_thread(void) {
    seen_parent = thread_word;
    seen_value = (u32)local_value();
    seen_number = (u32)own_number();
    shared_value = seen_number;
    line("process", (word)call3(SYS_getpid, 0, 0, 0) != own_number());
    return 7;
}

static void set_local(void) {
    main_local.self = &main_local;
    main_local.value = 11;
    if (call3(SYS_arch_prctl, 0x1002, (word)&main_local, 0)) leave(120);
}

static void threads(void) {
    set_local();
    sword tid = start_thread(report_thread);
    join_thread();
    line("started", tid > 0);
    line("told parent", seen_parent == (u32)tid);
    line("number", seen_number == (u32)tid);
    line("thread local", seen_value);
    line("main local", local_value());
    line("shared", shared_value == (u32)tid);
    line("cleared", thread_word);
}

static volatile u32 handled_by;

static void on_mark(int signal) {
    (void)signal;
    handled_by = (u32)own_number();
}

static volatile u32 ready, release;

static int waiting_thread(void) {
    ready = 1;
    futex(&ready, WAKE, 1, 0, 0);
    while (!release) futex(&release, WAIT, 0, 0, 0);
    return 0;
}

static void thread_signals(void) {
    set_local();
    act(SIG_USR, (word)on_mark, 0, 0);
    sword tid = start_thread(waiting_thread);
    while (!ready) futex(&ready, WAIT, 0, 0, 0);
    word pid = (word)call3(SYS_getpid, 0, 0, 0);
    line("sent", (word)call3(CALL_TGKILL, pid, (word)tid, SIG_USR));
    release = 1;
    futex(&release, WAKE, 1, 0, 0);
    join_thread();
    line("handled by thread", handled_by == (u32)tid);
    line("handled by me", (word)call3(CALL_TGKILL, pid, pid, SIG_USR));
    line("mine", handled_by == (u32)own_number());
    line("nobody", (word)call3(CALL_TKILL, 999999, 0, 0));
}

static int exit_group_thread(void) {
    text("thread ends all\n");
    leave(9);
}

static void thread_ends(void) {
    set_local();
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        start_thread(exit_group_thread);
        for (;;) call3(SYS_nanosleep, (word)&(struct timespec){1, 0}, 0, 0);
    }
    reap(pid);
}

static volatile u32 own = 5;

static void wake_all(const char *name, volatile u32 *at, word op, word bits) {
    line(name, (word)futex(at, op, 100, 0, bits));
}

static void futexes(void) {
    struct timespec soon = {0, 10000000}, none = {0, 0}, past = {0, 1}, later;
    line("different", (word)futex(&own, WAIT | OWN, 6, 0, 0));
    line("timed out", (word)futex(&own, WAIT | OWN, 5, &soon, 0));
    line("no time", (word)futex(&own, WAIT, 5, &none, 0));
    line("past", (word)futex(&own, WAIT_BITSET | OWN, 5, &past, 1));
    line("past real", (word)futex(&own, WAIT_BITSET | OWN | REAL, 5, &past, 1));
    call3(SYS_clock_gettime, 1, (word)&later, 0);
    later.seconds += 0;
    later.nanos = 0;
    line("until", (word)futex(&own, WAIT_BITSET | OWN, 5, &later, 1));
    line("nobody", (word)futex(&own, WAKE | OWN, 100, 0, 0));
    line("unaligned", (word)futex((volatile u32 *)((char *)&own + 1), WAIT, 5, 0, 0));
    line("no bits", (word)futex(&own, WAIT_BITSET, 5, 0, 0));
    line("nowhere", (word)futex((volatile u32 *)16, WAIT, 0, 0, 0));
    volatile u32 *shared = (volatile u32 *)map(0, 4096, 3, 0x21, (word)-1);
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        shared[1] = 1;
        leave((int)futex(shared, WAIT_BITSET, 0, 0, 2));
    }
    while (!shared[1]) {}
    sleep_for(50);
    wake_all("no bit", shared, WAKE_BITSET, 4);
    wake_all("own queue", shared, WAKE | OWN, 0);
    wake_all("bit", shared, WAKE_BITSET, 2);
    reap(pid);
}

struct robust { struct robust *next; u32 word_; };
struct head { struct robust *next; sword offset; struct robust *pending; };
static struct head robust_head;
static struct robust held;

static int holds_lock(void) {
    robust_head.next = &held;
    robust_head.offset = 8;
    held.next = (struct robust *)&robust_head;
    held.word_ = (u32)own_number();
    line("registered", (word)call3(CALL_ROBUST, (word)&robust_head, sizeof robust_head, 0));
    return 0;
}

static void robust(void) {
    set_local();
    line("short", (word)call3(CALL_ROBUST, (word)&robust_head, 12, 0));
    start_thread(holds_lock);
    join_thread();
    line("died", held.word_ == DIED);
}

// 実時間のタイマー。
struct spec { struct timespec every, first; };
struct value { sword seconds, micros; };
struct interval { struct value every, first; };

static void on_alarm(int signal, struct info *info) {
    line("alarm", (word)signal);
    line("code", (word)info->code);
}

static void timers(void) {
    act(14, (word)on_alarm, SA_SIGINFO, 0);
    line("none", (word)call3(CALL_ALARM, 0, 0, 0));
    line("set", (word)call3(CALL_ALARM, 5, 0, 0));
    line("left", (word)call3(CALL_ALARM, 0, 0, 0));
    struct interval wanted = {{0, 0}, {0, 100000}}, left = {{9, 9}, {9, 9}};
    line("armed", (word)call3(CALL_SETITIMER, 0, (word)&wanted, (word)&left));
    line("before", left.first.seconds == 0 && left.first.micros == 0);
    line("paused", (word)call3(CALL_PAUSE, 0, 0, 0));
    line("read", (word)call3(CALL_GETITIMER, 0, (word)&left, 0));
    line("spent", left.first.seconds == 0 && left.first.micros == 0);
    line("bad", (word)call3(CALL_SETITIMER, 3, (word)&wanted, 0));
}

struct sigevent { word value; int signo, notify, tid, pad[11]; };
static volatile int ticks;

static void on_tick(int signal, struct info *info, struct user_context *user) {
    (void)user;
    ticks++;
    line("tick", (word)signal);
    line("code", (word)info->code);
    line("timer", info->first & 0xFFFFFFFF);
    line("overrun", info->first >> 32);
    line("value", (word)info->second | (word)info->third << 32);
}

static void posix_timers(void) {
    act(10, (word)on_tick, SA_SIGINFO, 0);
    struct sigevent event = {0x1122334455667788ul, 10, 0, 0, {0}};
    int id = -1;
    line("created", (word)call3(CALL_TIMER_CREATE, 1, (word)&event, (word)&id));
    line("id", (word)id);
    struct spec wanted = {{0, 0}, {0, 100000000}}, left = {{9, 9}, {9, 9}};
    line("set", (word)call4(CALL_TIMER_SETTIME, (word)id, 0, (word)&wanted, (word)&left));
    line("was", (word)(left.first.seconds | left.first.nanos));
    line("running", (word)call3(CALL_TIMER_GETTIME, (word)id, (word)&left, 0));
    line("remaining", left.first.seconds == 0 && left.first.nanos > 0);
    line("paused", (word)call3(CALL_PAUSE, 0, 0, 0));
    line("overruns", (word)call3(CALL_TIMER_OVERRUN, (word)id, 0, 0));
    line("deleted", (word)call3(CALL_TIMER_DELETE, (word)id, 0, 0));
    line("gone", (word)call3(CALL_TIMER_DELETE, (word)id, 0, 0));
    line("bad clock", (word)call3(CALL_TIMER_CREATE, 99, 0, (word)&id));
}

// 決まった番地の呼び出し (vsyscall)。カーネルの番地の場面は、CR2 などの記録が前の例外のまま残るので、シグナルの番号と原因と番地と RAX を見る。
#define VSYSCALL 0xffffffffff600000ul

static void on_refused(int signal, struct info *info, struct user_context *user) {
    line("refused", (word)signal);
    line("code", (word)info->code);
    line("address", info->first);
    line("ip", user->machine.ip);
    line("ax", user->machine.ax);
    // 呼び出しは戻り先を積んだまま失敗するので、呼んだ所へ戻る。
    user->machine.ip = *(word *)user->machine.sp;
    user->machine.sp += 8;
}

static void refused_call(word entry, word first, word second) { ((long (*)(word, word))entry)(first, second); }

// `/proc/self/maps` の最後の行 (決まった番地のページ) を書く。
static void last_mapping(void) {
    static char text[65536];
    long fd = call3(2, (word) "/proc/self/maps", 0, 0), total = 0, got = 0;
    while ((got = call3(CALL_READ_MAPS, (word)fd, (word)(text + total), sizeof(text) - total)) > 0) total += got;
    long at = total - 1;
    while (at > 0 && text[at - 1] != '\n') at--;
    put(text + at, (word)(total - at));
}

static void vsyscall(void) {
    act(SIGSEGV, (word)on_refused, SA_SIGINFO | SA_NODEFER, 0);
    static long seconds, time[2];
    static unsigned processor = 9, node = 9;
    long (*now)(long *) = (long (*)(long *))(VSYSCALL + 0x400);
    long (*day)(void *, void *) = (long (*)(void *, void *))VSYSCALL;
    long (*where)(unsigned *, unsigned *, void *) = (long (*)(unsigned *, unsigned *, void *))(VSYSCALL + 0x800);
    line("time", now(&seconds) == seconds && seconds > 1000000000);
    line("time without room", now(0) >= seconds);
    line("day", (word)day(time, 0));
    line("day agrees", time[0] >= seconds && time[1] < 1000000);
    line("processor", (word)where(&processor, &node, 0));
    line("node", node);
    line("numbered", processor < 4096);
    refused_call(VSYSCALL + 0x400, 8, 0);
    refused_call(VSYSCALL, 0, 8);
    refused_call(VSYSCALL + 0x800, 8, 0);
    refused_call(VSYSCALL + 0x400, 0xffff800000000000ul, 0);
    refused_call(VSYSCALL + 4, 0, 0);
    refused_call(VSYSCALL + 0xc00, 0, 0);
    last_mapping();
}

// セグメントレジスタの読み書きと ENTER。読み込めないセレクタは #GP の SIGSEGV で、番号と誤りの符号を書く。
static void on_selector(int signal, struct info *info, struct user_context *user) {
    line("refused", (word)signal);
    line("code", (word)info->code);
    line("trap", user->machine.trap);
    line("error", user->machine.error);
    user->machine.ip = resume_at;
}

static void segments(void) {
    act(SIGSEGV, (word)on_selector, SA_SIGINFO | SA_NODEFER, 0);
    word value = 0;
    __asm__ volatile("mov %%cs, %0" : "=r"(value)); line("cs", value);
    __asm__ volatile("mov %%ss, %0" : "=r"(value)); line("ss", value);
    __asm__ volatile("mov %%ds, %0" : "=r"(value)); line("ds", value);
    __asm__ volatile("mov %%es, %0" : "=r"(value)); line("es", value);
    __asm__ volatile("mov %%fs, %0" : "=r"(value)); line("fs", value);
    __asm__ volatile("mov %%gs, %0" : "=r"(value)); line("gs", value);
    static const word selectors[] = {0, 3, 0x2b, 0x33, 0x7b, 0x10, 0x4, 0x63};
    for (word at = 0; at < sizeof(selectors) / sizeof(*selectors); at++) {
        word selector = selectors[at], base = 1;
        call3(CALL_ARCH_PRCTL, 0x1001, 0x12340000, 0);
        __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n mov %1, %%gs\n1:\n" : "=m"(resume_at) : "r"(selector) : "rax", "memory");
        __asm__ volatile("mov %%gs, %0" : "=r"(value));
        call3(CALL_ARCH_PRCTL, 0x1004, (word)&base, 0);
        line("loaded", value);
        line("base", base);
        __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n mov %1, %%ds\n1:\n" : "=m"(resume_at) : "r"(selector) : "rax", "memory");
        __asm__ volatile("mov %%ds, %0" : "=r"(value)); line("data", value);
        __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n mov %1, %%ss\n1:\n mov $0x2b, %%eax\n mov %%eax, %%ss\n" : "=m"(resume_at) : "r"(selector) : "rax", "memory");
    }
    // LSS・LFS・LGS は、読み込めるセレクタならレジスタへオフセットも書く。REX.W の付いた形は AMD の CPU がオフセットを
    // 32 ビットとして読むので、本物と比べる場面には 32 ビットの形だけを置く。
    static const word far_selectors[] = {0, 3, 0x2b, 0x33, 0x23, 0x10, 0x4};
    for (word at = 0; at < sizeof(far_selectors) / sizeof(*far_selectors); at++) {
        struct __attribute__((packed)) { u32 offset; unsigned short selector; } far32 = {0x55667788, (unsigned short)far_selectors[at]};
        word loaded = 0xaaaaaaaaaaaaaaaa;
        __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n lgsl %2, %k1\n1:\n" : "=m"(resume_at), "+r"(loaded) : "m"(far32) : "rax", "memory");
        line("far gs", loaded);
        loaded = 0xaaaaaaaaaaaaaaaa;
        __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n lfsl %2, %k1\n1:\n" : "=m"(resume_at), "+r"(loaded) : "m"(far32) : "rax", "memory");
        line("far fs", loaded);
        loaded = 0xaaaaaaaaaaaaaaaa;
        __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n lssl %2, %k1\n1:\n mov $0x2b, %%eax\n mov %%eax, %%ss\n" : "=m"(resume_at), "+r"(loaded) : "m"(far32) : "rax", "memory");
        line("far ss", loaded);
    }
    word pushed = 0;
    __asm__ volatile("push $0x2b\n pop %%fs\n push %%fs\n pop %0" : "=r"(pushed) : : "memory");
    line("popped", pushed);
    word saved = 0, frame = 0, outer[2] = {0x1111, 0x2222}, nested = 0, first = 0;
    __asm__ volatile("push %%rbp\n lea 16(%[outer]), %%rbp\n mov %%rsp, %[saved]\n enter $32, $3\n mov %%rbp, %[frame]\n mov -8(%%rbp), %[first]\n mov -16(%%rbp), %[nested]\n leave\n sub %%rsp, %[saved]\n pop %%rbp"
                     : [saved] "=&r"(saved), [frame] "=&r"(frame), [first] "=&r"(first), [nested] "=&r"(nested) : [outer] "r"(outer) : "memory");
    line("balanced", saved);
    line("first", first);
    line("second", nested);
}

// 表の番地・システムのレジスタ・記述子を調べる命令と、利用者のコードに許されない命令。値は Linux が決める。
#define TRIED(text, ...) __asm__ volatile("lea 1f(%%rip), %%rax\n mov %%rax, %0\n " text "\n1:\n" : "=m"(resume_at) : __VA_ARGS__ : "rax", "memory")

// 遠い分岐、呼び出し、復帰、IRET。移れないセレクタや番地は #GP の SIGSEGV。32 ビットのコードへは移らない。REX.W の付いた
// 遠い分岐と呼び出しは AMD の CPU が 32 ビットのオフセットとして読むので、m16:32 の形だけを置く。
static void far_transfers(void) {
    act(SIGSEGV, (word)on_selector, SA_SIGINFO | SA_NODEFER, 0);
    static const word selectors[] = {0x33, 0x30, 0x32, 0, 3, 0x10, 0x2b, 0x4, 0x63};
    for (word at = 0; at < sizeof(selectors) / sizeof(*selectors); at++) {
        struct __attribute__((packed)) { u32 offset; unsigned short selector; } pointer = {0, (unsigned short)selectors[at]};
        word landed = 0, code = 0, selector = selectors[at], saved = 0;
        // 分岐と呼び出し。
        __asm__ volatile("lea 2f(%%rip), %%rax\n mov %%eax, (%[pointer])\n lea 1f(%%rip), %%rax\n mov %%rax, %[resume]\n ljmpl *(%[pointer])\n"
                         "2: mov $1, %[landed]\n mov %%cs, %[code]\n1:\n"
                         : [resume] "=m"(resume_at), [landed] "+r"(landed), [code] "+r"(code) : [pointer] "r"(&pointer) : "rax", "memory");
        line("jumped", landed); line("jumped code", code);
        landed = code = 0;
        __asm__ volatile("mov %%rsp, %[saved]\n sub $128, %%rsp\n lea 2f(%%rip), %%rax\n mov %%eax, (%[pointer])\n lea 1f(%%rip), %%rax\n mov %%rax, %[resume]\n"
                         " lcalll *(%[pointer])\n jmp 1f\n2: mov $1, %[landed]\n mov 4(%%rsp), %k[code]\n lretl\n1: mov %[saved], %%rsp\n"
                         : [resume] "=m"(resume_at), [landed] "+r"(landed), [code] "+r"(code), [saved] "=&r"(saved) : [pointer] "r"(&pointer) : "rax", "memory");
        line("called", landed); line("pushed code", code);
        // 復帰。即値の分も RSP を進める。
        landed = code = 0;
        word moved = 0;
        __asm__ volatile("mov %%rsp, %[saved]\n sub $128, %%rsp\n lea 1f(%%rip), %%rax\n mov %%rax, %[resume]\n mov %%rsp, %[moved]\n sub $8, %%rsp\n"
                         " push %[selector]\n lea 2f(%%rip), %%rax\n push %%rax\n lretq $8\n2: mov $1, %[landed]\n mov %%cs, %[code]\n sub %%rsp, %[moved]\n1: mov %[saved], %%rsp\n"
                         : [resume] "=m"(resume_at), [landed] "+r"(landed), [code] "+r"(code), [saved] "=&r"(saved), [moved] "=&r"(moved) : [selector] "r"(selector) : "rax", "memory");
        line("returned", landed); line("returned code", code);
        if (landed) line("released", moved);
        // IRET の CS。
        landed = code = 0;
        word flags = 0;
        __asm__ volatile("mov %%rsp, %[saved]\n sub $128, %%rsp\n lea 1f(%%rip), %%rax\n mov %%rax, %[resume]\n mov %%rsp, %[moved]\n"
                         " push $0x2b\n push %[moved]\n push $0xcd7\n push %[selector]\n lea 2f(%%rip), %%rax\n push %%rax\n iretq\n"
                         "2: mov $1, %[landed]\n mov %%cs, %[code]\n pushf\n pop %[flags]\n cld\n sub %%rsp, %[moved]\n1: mov %[saved], %%rsp\n"
                         : [resume] "=m"(resume_at), [landed] "+r"(landed), [code] "+r"(code), [flags] "+r"(flags), [saved] "=&r"(saved), [moved] "=&r"(moved) : [selector] "r"(selector) : "rax", "memory");
        line("interrupted", landed); line("interrupted code", code);
        if (landed) { line("interrupted flags", flags); line("interrupted stack", moved); }
        // IRET の SS。
        landed = 0;
        __asm__ volatile("mov %%rsp, %[saved]\n sub $128, %%rsp\n lea 1f(%%rip), %%rax\n mov %%rax, %[resume]\n mov %%rsp, %[moved]\n"
                         " push %[selector]\n push %[moved]\n push $0x202\n push $0x33\n lea 2f(%%rip), %%rax\n push %%rax\n iretq\n"
                         "2: mov $1, %[landed]\n1: mov %[saved], %%rsp\n"
                         : [resume] "=m"(resume_at), [landed] "+r"(landed), [saved] "=&r"(saved), [moved] "=&r"(moved) : [selector] "r"(selector) : "rax", "memory");
        line("stack selector", landed);
    }
    // 正準でない番地と、NT の立った IRET。
    word saved = 0, landed = 0;
    __asm__ volatile("mov %%rsp, %[saved]\n sub $128, %%rsp\n lea 1f(%%rip), %%rax\n mov %%rax, %[resume]\n push $0x33\n mov $0x8000000000000000, %%rax\n push %%rax\n lretq\n1: mov %[saved], %%rsp\n"
                     : [resume] "=m"(resume_at), [saved] "=&r"(saved) : : "rax", "memory");
    __asm__ volatile("mov %%rsp, %[saved]\n sub $128, %%rsp\n lea 1f(%%rip), %%rax\n mov %%rax, %[resume]\n pushf\n orq $0x4000, (%%rsp)\n popf\n"
                     " push $0x2b\n push %[saved]\n push $0x202\n push $0x33\n lea 2f(%%rip), %%rax\n push %%rax\n iretq\n2: mov $1, %[landed]\n1: mov %[saved], %%rsp\n pushf\n andq $~0x4000, (%%rsp)\n popf\n"
                     : [resume] "=m"(resume_at), [saved] "=&r"(saved), [landed] "+r"(landed) : : "rax", "memory");
    line("nested task", landed);
    // 呼び出しは、分岐先が移れなくても積まない。
    word pushed = 0x1111;
    struct __attribute__((packed)) { u32 offset; unsigned short selector; } refused = {0, 0x10};
    __asm__ volatile("mov %%rsp, %[saved]\n sub $128, %%rsp\n push %[pushed]\n add $8, %%rsp\n lea 1f(%%rip), %%rax\n mov %%rax, %[resume]\n lcalll *(%[pointer])\n1: mov -8(%%rsp), %[pushed]\n mov %[saved], %%rsp\n"
                     : [resume] "=m"(resume_at), [saved] "=&r"(saved), [pushed] "+r"(pushed) : [pointer] "r"(&refused) : "rax", "memory");
    line("untouched", pushed);
}

static void system_instructions(void) {
    act(SIGSEGV, (word)on_fault, SA_SIGINFO, 0);
    act(SIGILL, (word)on_fault, SA_SIGINFO, 0);
    act(SIGTRAP, (word)on_fault, SA_SIGINFO, 0);
    fault_page = 0;
    resume_at = 0;
    static u8 table[16];
    __asm__ volatile("sgdt %0" : "=m"(table));
    line("global limit", (word)table[0] | (word)table[1] << 8);
    line("global base", *(volatile word *)(table + 2));
    __asm__ volatile("sidt %0" : "=m"(table));
    line("interrupt base", *(volatile word *)(table + 2));
    static const word selectors[] = {0, 0x23, 0x2b, 0x33, 0x3b, 0x10, 0x53, 0x4, 0x2f, 0x7b};
    word value;
    __asm__ volatile("str %0" : "=r"(value)); line("task", value);
    __asm__ volatile("sldt %0" : "=r"(value)); line("local", value);
    __asm__ volatile("smsw %0" : "=r"(value)); line("status", value);
    value = ~(word)0;
    __asm__ volatile("str %w0" : "+r"(value)); line("narrow task", value);
    value = ~(word)0;
    __asm__ volatile("smsw %k0" : "+r"(value)); line("double status", value);
    for (word at = 0; at < sizeof(selectors) / sizeof(*selectors); at++) {
        word selector = selectors[at], access = 5, limit = 5;
        u8 allowed, readable, writable;
        __asm__ volatile("lar %1, %0\n setz %2" : "+r"(access), "+r"(selector), "=q"(allowed));
        line("access", access);
        line("allowed", allowed);
        __asm__ volatile("lsl %1, %0\n setz %2" : "+r"(limit), "+r"(selector), "=q"(allowed));
        // 番号 15 の限界は CPU の番号。
        line("limit", selector >> 3 == 15 ? allowed : limit);
        unsigned short short_selector = (unsigned short)selector;
        __asm__ volatile("verr %1\n setz %0\n verw %1\n setz %2" : "=q"(readable), "+m"(short_selector), "=q"(writable));
        line("readable", readable);
        line("writable", writable);
    }
    word page = map(0, 8192, 3, 0x22, (word)-1);
    if (call3(SYS_mprotect, page + 4096, 4096, 1)) leave(105);
    TRIED("sgdt (%1)", "r"(page + 4090));
    line("partly written", *(volatile word *)(page + 4088));
    TRIED("sidt (%1)", "r"(page + 4096));
    TRIED("str (%1)", "r"((word)0xffff800000000000));
    TRIED("smsw (%1)", "r"((word)0x8000000000000000));
    TRIED("sldt (%1)", "r"((word)-1));
    TRIED(".byte 0x48, 0x26, 0x0f, 0x00, 0xc8", "c"((word)0));
    TRIED("verr (%1)", "r"((word)0));
    TRIED("cli", "r"((word)0));
    TRIED("hlt", "r"((word)0));
    TRIED("lgdt (%1)", "r"(table));
    TRIED("lldt %w1", "r"((word)0));
    TRIED("wbinvd", "r"((word)0));
    TRIED("mov %%cr0, %%rax", "r"((word)0));
    TRIED(".byte 0x0f, 0x20, 0xc8", "r"((word)0));
    TRIED("ud1 %%eax, %%eax", "r"((word)0));
    TRIED(".byte 0xf1", "r"((word)0));
    line("finished", 1);
}

int start(word *stack) {
    drop_vdso(stack);
    word count = stack[0];
    const char *scene = count > 1 ? (const char *)stack[2] : "";
    if (same(scene, "segmentation")) segmentation();
    else if (same(scene, "outside")) outside();
    else if (same(scene, "arithmetic")) arithmetic();
    else if (same(scene, "state")) state();
    else if (same(scene, "redzone")) redzone();
    else if (same(scene, "nested")) nested();
    else if (same(scene, "pipe")) pipe();
    else if (same(scene, "overflow")) overflow();
    else if (same(scene, "bare")) bare();
    else if (same(scene, "broken")) broken();
    else if (same(scene, "ended")) ended();
    else if (same(scene, "interrupted")) interrupted();
    else if (same(scene, "sent")) sent();
    else if (same(scene, "threads")) threads();
    else if (same(scene, "thread_signals")) thread_signals();
    else if (same(scene, "thread_ends")) thread_ends();
    else if (same(scene, "futex")) futexes();
    else if (same(scene, "robust")) robust();
    else if (same(scene, "timers")) timers();
    else if (same(scene, "posix")) posix_timers();
    else if (same(scene, "vsyscall")) vsyscall();
    else if (same(scene, "segments")) segments();
    else if (same(scene, "system")) system_instructions();
    else if (same(scene, "far")) far_transfers();
    else leave(2);
    return 0;
}
