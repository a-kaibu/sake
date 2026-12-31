// x86-64 のシグナルを関数で受ける場面を引数の名前で一つ動かし、番地に依らない事実を書く。
#include "linux.h"

enum { CALL_PIPE = 22, CALL_CLOSE = 3, CALL_PAUSE = 34, CALL_FORK = 57, CALL_WAIT4 = 61, CALL_SIGRETURN = 15 };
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
    else leave(2);
    return 0;
}
