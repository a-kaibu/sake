// Arm64 のシグナルの場面が使う型と、枠の中身の書き出し。
#include "linux.h"

enum { CALL_KILL = 129, CALL_SIGRETURN = 139, CALL_PIPE2 = 59, CALL_CLONE = 220, CALL_WAIT4 = 260 };
enum { SIGILL = 4, SIGTRAP = 5, SIGBUS = 7, SIGUSR = 10, SIGSEGV = 11, SIGTERM = 15, SIGCHLD = 17 };
enum { SA_SIGINFO = 4, SA_RESTORER = 0x04000000, SA_ONSTACK = 0x08000000, SA_NODEFER = 0x40000000 };
#define SA_RESETHAND 0x80000000u
enum { FPSIMD_MAGIC = 0x46508001, ESR_MAGIC = 0x45535201 };

struct action { word handler, flags, restorer, mask; };
struct info { int number, error, code, padding; word first; u32 second, third; };
struct machine { word fault, regs[31], sp, pc, state; };
struct user_context { word flags, link; word stack_sp; int stack_flags, padding; word stack_size; word mask; u8 unused[120]; word aligned; struct machine machine; };
struct record { u32 magic, size; };
struct stack { word sp; int flags, padding; word size; };

// 関数の入口のレジスタ。`entry` が書く。
word entry_sp, entry_fp, entry_lr;
static void (*volatile inner)(int, struct info *, struct user_context *);
__asm__(".globl entry\n"
        "entry:\n"
        " adrp x9, entry_sp\n mov x10, sp\n str x10, [x9, :lo12:entry_sp]\n"
        " adrp x9, entry_fp\n str x29, [x9, :lo12:entry_fp]\n"
        " adrp x9, entry_lr\n str x30, [x9, :lo12:entry_lr]\n"
        " b dispatch\n");
void entry(void);
__attribute__((used)) void dispatch(int signal, struct info *info, struct user_context *user) { inner(signal, info, user); }

static volatile word resume_at, fault_page, count;

static void line(const char *name, word value) { hex(name, value); }

static void act(int signal, void (*handler)(int, struct info *, struct user_context *), word flags, word mask) {
    inner = handler;
    struct action new = {handler ? (word)entry : 0, flags, 0, mask};
    if (call4(SYS_rt_sigaction, (word)signal, (word)&new, 0, 8)) leave(101);
}

static word blocked(void) {
    word set = 0;
    if (call4(SYS_rt_sigprocmask, 0, 0, (word)&set, 8)) leave(102);
    return set;
}

// 浮動小数点の記録の先頭。
static u8 *floats(struct user_context *user) {
    u8 *at = (u8 *)&user->machine + sizeof(struct machine);
    return (u8 *)(((word)at + 15) & ~(word)15);
}

static void send(int signal) {
    call3(CALL_KILL, (word)call3(SYS_getpid, 0, 0, 0), (word)signal, 0);
}

// ucontext の後ろの記録の並び。
static void records(struct user_context *user) {
    u8 *at = floats(user);
    for (int i = 0; i < 8; i++) {
        struct record *record = (struct record *)at;
        if (!record->size) return;
        // (他の記録は CPU の機能で増えるので書かない)
        if (record->magic == FPSIMD_MAGIC) line("fpsimd", record->size);
        if (record->magic == ESR_MAGIC) line("esr", *(word *)(at + 8));
        at += record->size;
    }
}

static void report(int signal, struct info *info, struct user_context *user) {
    line("signal", (word)signal);
    line("number", (word)info->number);
    line("error", (word)info->error);
    line("code", (word)info->code);
    line("sp aligned", entry_sp % 16);
    line("info at", (word)info - entry_sp);
    line("context at", (word)user - entry_sp);
    line("record at", entry_fp - entry_sp);
    line("lr code", *(word *)entry_lr);
    line("uc flags", user->flags);
    line("uc link", user->link);
    line("uc stack", user->stack_sp ? 1 : 0);
    line("uc stack flags", (word)user->stack_flags);
    line("uc stack size", user->stack_size);
    line("uc mask", user->mask);
    line("blocked", blocked());
    // (他の欄は CPU の機能で値が変わる)
    line("state", user->machine.state & 0xF0000000);
    records(user);
}
