// Arm64 のシグナルを関数で受ける場面を引数の名前で一つ動かし、番地に依らない事実を書く。
#include "caughtarm.h"

// 戻る命令のページが、対応の並びに [vdso] の名前で載っているか。
static word listed(void) {
    static char text[16384];
    sword file = call4(56, (word)-100, (word)"/proc/self/maps", 0, 0);
    word size = 0;
    for (sword got = 1; got > 0 && size < sizeof text; size += (word)got) got = call3(63, (word)file, (word)(text + size), sizeof text - size);
    for (word at = 0; at + 6 <= size; at++)
        if (text[at] == '[' && text[at + 1] == 'v' && text[at + 2] == 'd' && text[at + 3] == 's' && text[at + 4] == 'o' && text[at + 5] == ']') return 1;
    return 0;
}

// 送ったシグナル: 枠の並びと、枠が覚える割り込まれた状態。
static void on_sent(int signal, struct info *info, struct user_context *user) {
    report(signal, info, user);
    line("sender", info->first == ((word)call3(SYS_getpid, 0, 0, 0) | (word)call3(SYS_getuid32, 0, 0, 0) << 32));
    line("fault address", user->machine.fault);
    line("x0", user->machine.regs[0]);
    line("x19", user->machine.regs[19]);
    line("record fp", *(word *)entry_fp == user->machine.regs[29]);
    line("record lr", *(word *)(entry_fp + 8) == user->machine.regs[30]);
    line("depth", user->machine.sp - entry_sp);
    line("record depth", user->machine.sp - entry_fp);
    u8 *fp = floats(user);
    line("fpsr fpcr", *(word *)(fp + 8));
    line("v8 low", *(word *)(fp + 16 + 8 * 16));
    line("v8 high", *(word *)(fp + 16 + 8 * 16 + 8));
    line("vdso listed", listed());
}

static void sent(void) {
    act(SIGUSR, on_sent, SA_SIGINFO, 1u << (SIGTERM - 1));
    register word kept __asm__("x19") = 0x1919;
    __asm__ volatile("fmov d8, %0\n msr fpsr, xzr\n" : : "r"((word)0x8888), "r"(kept) : "v8");
    send(SIGUSR);
    line("kept", kept);
    line("after blocked", blocked());
}

// 関数は割り込まれた浮動小数点のまま始まり、戻ると枠の値になる。ucontext と像の書き替えは戻った先に移る。
static void on_change(int signal, struct info *info, struct user_context *user) {
    word vector = 0, control = 0;
    __asm__ volatile("fmov %0, d8\n mrs %1, fpcr\n" : "=r"(vector), "=r"(control));
    line("entry v8", vector);
    line("entry fpcr", control);
    __asm__ volatile("fmov d8, %0\n msr fpcr, %1\n" : : "r"((word)0x1111), "r"((word)0x400000) : "v8");
    u8 *fp = floats(user);
    *(word *)(fp + 16 + 9 * 16) = 0x9999;
    user->machine.regs[19] = 0x2020;
    user->machine.regs[0] = 77;
    user->mask |= 1u << (SIGTERM - 1);
    (void)signal;
    (void)info;
}

static void change(void) {
    act(SIGUSR, on_change, SA_SIGINFO, 0);
    register word kept __asm__("x19") = 1;
    word vector = 0, other = 0, control = 0;
    register word x8 __asm__("x8") = CALL_KILL;
    register word x0 __asm__("x0") = (word)call3(SYS_getpid, 0, 0, 0);
    register word x1 __asm__("x1") = SIGUSR;
    __asm__ volatile("fmov d8, %3\n svc #0\n fmov %1, d8\n fmov %2, d9\n mrs %4, fpcr\n" : "+r"(x0), "=r"(vector), "=r"(other), "+r"(kept), "=r"(control) : "r"(x8), "r"(x1) : "v8", "v9", "memory");
    line("answer", x0);
    line("x19", kept);
    line("v8", vector);
    line("v9", other);
    line("fpcr", control);
    line("blocked", blocked());
}

static void on_fault(int signal, struct info *info, struct user_context *user) {
    report(signal, info, user);
    line("address is fault", info->first == user->machine.fault);
    line("address offset", signal == SIGSEGV && fault_page ? info->first - fault_page : 0);
    line("address is pc", info->first == user->machine.pc);
    line("address is sp", info->first == user->machine.sp);
    line("fault address", user->machine.fault);
    if (signal == SIGSEGV && fault_page && call3(SYS_mprotect, fault_page, 4096, 3)) leave(104);
    if (resume_at) user->machine.pc = resume_at;
}

#define AFTER(code, ...) __asm__ volatile("adr x9, 1f\n str x9, %0\n" code "1:\n" : "=m"(resume_at) : __VA_ARGS__ : "x9", "x10", "memory")

static void memory(void) {
    act(SIGSEGV, on_fault, SA_SIGINFO, 1u << (SIGUSR - 1));
    word page = map(0, 4096, 0, 0x22, (word)-1);
    fault_page = page;
    *(volatile int *)(page + 8) = 42;
    line("written", (word)*(volatile int *)(page + 8));
    if (call3(SYS_mprotect, page, 4096, 1)) leave(105);
    line("read", (word)*(volatile int *)(page + 8));
    *(volatile int *)(page + 12) = 7;
    line("after", (word)*(volatile int *)(page + 12));
    fault_page = 0;
    AFTER(" mov x10, #16\n ldr x10, [x10]\n", "r"(page));
    line("after null", 1);
    AFTER(" blr %1\n", "r"(page + 64));
    line("after execute", 1);
}

static void instructions(void) {
    act(SIGILL, on_fault, SA_SIGINFO, 0);
    act(SIGTRAP, on_fault, SA_SIGINFO, 0);
    act(SIGBUS, on_fault, SA_SIGINFO, 0);
    AFTER(" udf #0\n", "r"(0));
    line("after undefined", 1);
    AFTER(" brk #7\n", "r"(0));
    line("after breakpoint", 1);
    __asm__ volatile("adr x9, 1f\n str x9, %0\n mov x10, sp\n sub sp, sp, #8\n str xzr, [sp]\n1:\n mov sp, x10\n" : "=m"(resume_at) : : "x9", "x10", "memory");
    line("after stack", 1);
}

static void on_after(int signal, struct info *info, struct user_context *user) {
    line("later", (word)signal);
    line("later fault", user->machine.fault);
    records(user);
    (void)info;
}

// 例外の番地と症候は、後の送ったシグナルの枠にも残るか。
static void later(void) {
    act(SIGSEGV, on_fault, SA_SIGINFO, 0);
    AFTER(" mov x10, #24\n ldr x10, [x10]\n", "r"(0));
    act(SIGUSR, on_after, SA_SIGINFO, 0);
    send(SIGUSR);
    act(SIGTRAP, on_fault, SA_SIGINFO, 0);
    AFTER(" brk #1\n", "r"(0));
    act(SIGUSR, on_after, SA_SIGINFO, 0);
    send(SIGUSR);
    // 未定義の命令は、残っていた番地と症候を消す。
    act(SIGILL, on_fault, SA_SIGINFO, 0);
    AFTER(" udf #0\n", "r"(0));
    act(SIGUSR, on_after, SA_SIGINFO, 0);
    send(SIGUSR);
    act(SIGBUS, on_fault, SA_SIGINFO, 0);
    word page = map(0, 4096, 3, 0x22, (word)-1);
    AFTER(" add x10, %1, #14\n ldaxp x9, x10, [x10]\n", "r"(page));
    __asm__ volatile("adr x9, 1f\n str x9, %0\n adr x10, 1f\n add x10, x10, #2\n br x10\n1:\n" : "=m"(resume_at) : : "x9", "x10", "memory");
    line("after branch", 1);
}

// 対応の並びのうち名前が [ で始まる行と、新しい 1 ページの置き場所。
static void maps(void) {
    static char text[16384];
    sword file = call4(56, (word)-100, (word)"/proc/self/maps", 0, 0);
    word size = 0;
    for (sword got = 1; got > 0 && size < sizeof text; size += (word)got) got = call3(63, (word)file, (word)(text + size), sizeof text - size);
    word from = 0, named = 0;
    for (word at = 0; at < size; at++) {
        if (text[at] == '[') named = 1;
        if (text[at] != '\n') continue;
        if (named) call3(64, 1, (word)(text + from), at + 1 - from);
        from = at + 1;
        named = 0;
    }
    line("page", map(0, 4096, 3, 0x22, (word)-1));
}

static u8 other[16384] __attribute__((aligned(16)));

static void on_stacked(int signal, struct info *info, struct user_context *user) {
    struct stack now = {0, 0, 0, 0};
    call3(SYS_sigaltstack, 0, (word)&now, 0);
    line("depth", count);
    line("on stack", (word)now.flags);
    line("inside", entry_sp - (word)other < sizeof other);
    line("saved flags", (word)user->stack_flags);
    line("blocked", blocked());
    if (count++ < 2) send(signal);
    (void)info;
}

static void alternate(void) {
    struct stack new = {(word)other, 0, 0, sizeof other};
    if (call3(SYS_sigaltstack, (word)&new, 0, 0)) leave(106);
    act(SIGUSR, on_stacked, SA_SIGINFO | SA_ONSTACK | SA_NODEFER, 0);
    send(SIGUSR);
    line("done", count);
}

static void on_once(int signal, struct info *info, struct user_context *user) {
    line("once", (word)signal);
    (void)info;
    (void)user;
}

// SA_RESETHAND は一度で既定に戻り、二度目で終わる。
static void once(void) {
    act(SIGUSR, on_once, SA_RESETHAND, 0);
    send(SIGUSR);
    struct action old;
    if (call4(SYS_rt_sigaction, SIGUSR, 0, (word)&old, 8)) leave(103);
    line("handler", old.handler);
    send(SIGUSR);
    line("survived", 1);
}

// 枠を置けないスタックでは SIGSEGV。
static void overflow(void) {
    act(SIGUSR, on_once, 0, 0);
    word pid = (word)call3(SYS_getpid, 0, 0, 0);
    __asm__ volatile("mov x10, sp\n mov x9, #16\n mov sp, x9\n mov x8, #129\n mov x0, %0\n mov x1, #10\n svc #0\n mov sp, x10\n" : : "r"(pid) : "x0", "x1", "x8", "x9", "x10", "memory");
    line("survived", 1);
}

static void on_broken(int signal, struct info *info, struct user_context *user) {
    u8 *fp = floats(user);
    line("breaking", (word)signal);
    *(u32 *)fp = 0x1234;
    (void)info;
}

// 記録の並びを壊した枠から戻ると SIGSEGV。
static void broken(void) {
    act(SIGUSR, on_broken, SA_SIGINFO, 0);
    send(SIGUSR);
    line("survived", 1);
}

static void children(void) {
    act(SIGCHLD, on_once, 0, 0);
    sword child = call5(CALL_CLONE, SIGCHLD, 0, 0, 0, 0);
    if (!child) leave(3);
    int status = 0;
    sword got = call4(CALL_WAIT4, (word)-1, (word)&status, 0, 0);
    while (got == -4) got = call4(CALL_WAIT4, (word)-1, (word)&status, 0, 0);
    line("reaped", got == child);
    line("status", (word)status);
}

int start(word *stack) {
    const char *scene = stack[0] > 1 ? (const char *)stack[2] : "";
    if (same(scene, "sent")) sent();
    else if (same(scene, "change")) change();
    else if (same(scene, "memory")) memory();
    else if (same(scene, "instructions")) instructions();
    else if (same(scene, "alternate")) alternate();
    else if (same(scene, "once")) once();
    else if (same(scene, "overflow")) overflow();
    else if (same(scene, "broken")) broken();
    else if (same(scene, "children")) children();
    else if (same(scene, "later")) later();
    else if (same(scene, "maps")) maps();
    else return 2;
    return 0;
}
