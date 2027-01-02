// ptrace の場面を引数の名前で一つ動かし、番号に依らない事実を書く。順は wait4 とパイプで決める。i386 と x86-64。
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

#ifdef __x86_64__
enum { CALL_FORK = 57, CALL_EXECVE = 59, CALL_PTRACE = 101, CALL_KILL = 62, CALL_PIPE = 22, CALL_WAIT4 = 61, CALL_CLONE = 56, CALL_NANOSLEEP = 35, CALL_TGKILL = 234, CALL_WAITID = 247, CALL_VM_READ = 310, CALL_VM_WRITE = 311, CALL_SUSPEND = 130 };
#else
enum { CALL_FORK = 2, CALL_EXECVE = 11, CALL_PTRACE = 26, CALL_KILL = 37, CALL_PIPE = 42, CALL_WAIT4 = 114, CALL_CLONE = 120, CALL_NANOSLEEP = 162, CALL_TGKILL = 270, CALL_WAITID = 284, CALL_VM_READ = 347, CALL_VM_WRITE = 348, CALL_SUSPEND = 179 };
#endif
enum { TRACEME = 0, PEEKTEXT = 1, PEEKDATA = 2, PEEKUSER = 3, POKETEXT = 4, POKEDATA = 5, POKEUSER = 6, CONT = 7, KILL = 8, SINGLESTEP = 9, GETREGS = 12, SETREGS = 13, ATTACH = 16, DETACH = 17, SYSCALL = 24, SETOPTIONS = 0x4200, GETEVENTMSG = 0x4201, GETSIGINFO = 0x4202, SETSIGINFO = 0x4203, SEIZE = 0x4206, PEEKSIGINFO = 0x4209, GETSIGMASK = 0x420a, SETSIGMASK = 0x420b, INTERRUPT = 0x4207, LISTEN = 0x4208 };
enum { SIGINT = 2, SIGTRAP = 5, SIGKILL = 9, SIGUSR1 = 10, SIGUSR2 = 12, SIGCHLD = 17, SIGCONT = 18, SIGSTOP = 19 };
enum { TRACESYSGOOD = 1, EXITKILL = 0x100000, WNOHANG = 1, WUNTRACED = 2, WEXITED = 4, WNOWAIT = 0x1000000, P_PID = 1 };

#ifdef __x86_64__
struct regs {
    word r15, r14, r13, r12, bp, bx, r11, r10, r9, r8, ax, cx, dx, si, di, orig_ax, ip, cs, flags, sp, ss, fs_base, gs_base, ds, es, fs, gs;
};
struct information {
    int signo, error, code, padding;
    int fields[28];
};
// システムコールの引数の一つ目・二つ目・六つ目のレジスタ。
#define ARGUMENT1 di
#define ARGUMENT2 si
#define ARGUMENT6 r9
// レジスタの組の始めの三つ。
#define WORD0 r15
#define WORD1 r14
#define WORD2 r13
// `struct user` のデバッグレジスタの位置と、読めない位置。
enum { DEBUG_AT = 848, OUTSIDE_AT = 928, ODD_AT = 4 };
// `waitid` の siginfo の si_status の位置 (int の数)。
enum { WAITID_STATUS = 6 };
#else
struct regs {
    word bx, cx, dx, si, di, bp, ax, ds, es, fs, gs, orig_ax, ip, cs, flags, sp, ss;
};
struct information {
    int signo, error, code;
    int fields[29];
};
#define ARGUMENT1 bx
#define ARGUMENT2 cx
#define ARGUMENT6 bp
#define WORD0 bx
#define WORD1 cx
#define WORD2 dx
enum { DEBUG_AT = 252, OUTSIDE_AT = 284, ODD_AT = 2 };
enum { WAITID_STATUS = 5 };
#endif
#define AT(field) __builtin_offsetof(struct regs, field)

// 名前と 10 進の値の一行を、一度の write で書く。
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

static sword ptrace(word request, sword pid, word address, word data) { return call4(CALL_PTRACE, request, (word)pid, address, data); }
static sword me(void) { return call3(SYS_getpid, 0, 0, 0); }
static sword fork_process(void) { return call3(CALL_FORK, 0, 0, 0); }
static void raise(int signal) { call3(CALL_KILL, (word)me(), (word)signal, 0); }

// 子の様子を一つ待って書く。
static int waited(sword pid) {
    int status = -1;
    sword got = call4(CALL_WAIT4, (word)pid, (word)&status, 0, 0);
    number("waited", got == pid);
    number("status", status);
    return status;
}

// 再開の答えは、子が次に止まるか終わってから書く (子の書く行と順番を競わない)。
static void resumed(const char *name, sword answer, sword pid) {
    waited(pid);
    number(name, answer);
}

// 追う側を待つ子にする。
static void traced(void) { number("traceme", ptrace(TRACEME, 0, 0, 0)); }

// 始めに SIGSTOP で止まる子を作る。親には子の番号、子には 0 が返る。
static sword stopped_child(void) {
    sword pid = fork_process();
    if (pid == 0) {
        traced();
        raise(SIGSTOP);
        return 0;
    }
    waited(pid);
    return pid;
}

static void errors(void) {
    int link[2], ready[2];
    call3(CALL_PIPE, (word)link, 0, 0);
    call3(CALL_PIPE, (word)ready, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        traced();
        number("again", ptrace(TRACEME, 0, 0, 0));
        char byte;
        call3(SYS_write, (word)ready[1], (word)"y", 1);
        call3(SYS_read, (word)link[0], (word)&byte, 1);
        leave(3);
    }
    char told;
    call3(SYS_read, (word)ready[0], (word)&told, 1);
    number("own", ptrace(CONT, me(), 0, 0));
    number("nobody", ptrace(CONT, 4000000, 0, 0));
    // 子が TRACEME を終えて走っている間は、止まっていないので ESRCH。
    word space = 0;
    number("running", ptrace(PEEKDATA, pid, (word)&space, (word)&space));
    raise(0);
    call3(SYS_write, (word)link[1], (word)"x", 1);
    waited(pid);
    number("gone", ptrace(CONT, pid, 0, 0));
}

static volatile int caught;
static void handler(int signal) { caught = signal; }
extern void restorer(void);
#ifdef __x86_64__
__asm__(".globl restorer\nrestorer:\n mov $15, %eax\n syscall\n");
#else
__asm__(".globl restorer\nrestorer:\n mov $173, %eax\n int $0x80\n");
#endif

static void catches(int signal) {
    struct { void (*handler)(int); word flags; void (*restorer)(void); word mask[2]; } action = { handler, 0x04000004, restorer, { 0, 0 } };
    call4(SYS_rt_sigaction, (word)signal, (word)&action, 0, 8);
}

static void stops(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        raise(SIGUSR1);
        number("survived", 1);
        catches(SIGUSR2);
        raise(SIGINT);
        number("caught", caught);
        leave(5);
    }
    resumed("resume", ptrace(CONT, pid, 0, 0), pid);
    struct information told;
    number("siginfo", ptrace(GETSIGINFO, pid, 0, (word)&told));
    number("signo", told.signo);
    number("code", told.code);
    number("sender", told.fields[0] == pid);
    number("bad signal", ptrace(CONT, pid, 0, 65));
    resumed("suppress", ptrace(CONT, pid, 0, 0), pid);
    // SIGINT を SIGUSR2 に差し替えると、子の関数が受ける。
    resumed("replace", ptrace(CONT, pid, 0, SIGUSR2), pid);
}

static void delivery(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        word mask[2] = { 1u << (SIGUSR1 - 1), 0 };
        catches(SIGUSR1);
        raise(SIGUSR2);
        call4(SYS_rt_sigprocmask, 0, (word)mask, 0, 8);
        number("first", caught);
        raise(SIGCHLD);
        number("blocked", caught);
        call4(SYS_rt_sigprocmask, 1, (word)mask, 0, 8);
        number("unblocked", caught);
        raise(SIGUSR2);
        leave(9);
    }
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    resumed("group stop", ptrace(CONT, pid, 0, SIGSTOP), pid);
    struct information told;
    number("group siginfo", ptrace(GETSIGINFO, pid, 0, (word)&told));
    ptrace(CONT, pid, 0, SIGUSR1);
    // 無視するシグナルでも止まる。
    waited(pid);
    // 止めているシグナルを注ぎ込むと、外したときにもう一度止まる。
    ptrace(CONT, pid, 0, SIGUSR1);
    waited(pid);
    ptrace(CONT, pid, 0, SIGUSR1);
    waited(pid);
    // 追う側の注ぎ込む SIGUSR2 の既定の動作は終了。
    ptrace(CONT, pid, 0, SIGUSR2);
    waited(pid);
}

static struct regs registers(sword pid) {
    struct regs regs = { 0 };
    number("getregs", ptrace(GETREGS, pid, 0, (word)&regs));
    return regs;
}

static void show(sword pid) {
    struct regs regs = registers(pid);
    number("orig", (sword)regs.orig_ax);
    // (getpid の答えは、番号そのものは書かない)
    number("ax", regs.orig_ax == SYS_getpid && (sword)regs.ax > 0 ? 1 : (sword)regs.ax);
    word message = 0;
    ptrace(GETEVENTMSG, pid, 0, (word)&message);
    number("message", (sword)message);
}

static void calls(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        sword own = me();
        number("pid", own > 0);
        number("close", call3(SYS_close, 1000, 0, 0));
        number("replaced", call3(SYS_getppid, 0, 0, 0));
        number("skipped", call3(SYS_getppid, 0, 0, 0));
        leave(4);
    }
    number("options", ptrace(SETOPTIONS, pid, 0, TRACESYSGOOD));
    number("unknown options", ptrace(SETOPTIONS, pid, 0, 0x400000));
    int count = 0;
    for (;;) {
        ptrace(SYSCALL, pid, 0, 0);
        if ((waited(pid) & 0x7F) != 0x7F) break;
        struct regs regs = registers(pid);
        if (regs.orig_ax == SYS_write) continue;
        show(pid);
        struct information told;
        ptrace(GETSIGINFO, pid, 0, (word)&told);
        number("signo", told.signo);
        number("code", told.code);
        if (regs.orig_ax == SYS_getppid) {
            count++;
            // 1 度目は出で答えを、2 度目は入りで番号を替えて呼び出しを飛ばす。
            if (count == 2) regs.ax = 1234, number("set", ptrace(SETREGS, pid, 0, (word)&regs));
            if (count == 3) regs.orig_ax = (word)-1, regs.ax = 77, number("skip", ptrace(SETREGS, pid, 0, (word)&regs));
        }
    }
}

__attribute__((noinline)) static int target(void) {
    __asm__ volatile("");
    return 41;
}

static volatile int variable = 7;
static const volatile int constant = 11;

static void memory(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        number("variable", variable);
        number("constant", constant);
        number("target", target());
        leave(6);
    }
    word value = 0;
    number("peek", ptrace(PEEKDATA, pid, (word)&variable, (word)&value));
    number("value", (sword)value);
    number("poke", ptrace(POKEDATA, pid, (word)&variable, 70));
    number("poke constant", ptrace(POKEDATA, pid, (word)&constant, 110));
    number("parent keeps", variable + constant);
    number("peek nowhere", ptrace(PEEKDATA, pid, 16, (word)&value));
    number("poke nowhere", ptrace(POKEDATA, pid, 16, 1));
    number("peek bad", ptrace(PEEKDATA, pid, (word)&variable, 16));
    number("peek user", ptrace(PEEKUSER, pid, AT(orig_ax), (word)&value));
    number("orig", (sword)value);
    number("peek debug", ptrace(PEEKUSER, pid, DEBUG_AT, (word)&value));
    number("debug", (sword)value);
    number("peek outside", ptrace(PEEKUSER, pid, OUTSIDE_AT, (word)&value));
    number("peek odd", ptrace(PEEKUSER, pid, ODD_AT, (word)&value));
    number("poke outside", ptrace(POKEUSER, pid, OUTSIDE_AT, 0));
    // 関数の始めに INT3 を置く。
    word original = 0;
    ptrace(PEEKTEXT, pid, (word)target, (word)&original);
    number("poke text", ptrace(POKETEXT, pid, (word)target, (original & ~0xFFu) | 0xCC));
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    struct regs regs = registers(pid);
    number("breakpoint", regs.ip == (word)target + 1);
    struct information told;
    ptrace(GETSIGINFO, pid, 0, (word)&told);
    number("code", told.code);
    ptrace(POKETEXT, pid, (word)target, original);
    regs.ip = (word)target;
    number("poke ip", ptrace(POKEUSER, pid, AT(ip), regs.ip));
    number("poke ax", ptrace(POKEUSER, pid, AT(ax), 0));
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

// INT3 の後の決まった命令を一つずつ進める。
extern char stepped_code[];
#ifdef __x86_64__
__asm__(".pushsection .text\n.globl stepped_code\nstepped_code:\n int3\n nop\n mov $39, %eax\n syscall\n inc %eax\n pushf\n popf\n nop\n ret\n.popsection\n");
#else
__asm__(".pushsection .text\n.globl stepped_code\nstepped_code:\n int3\n nop\n mov $20, %eax\n int $0x80\n inc %eax\n pushf\n popf\n nop\n ret\n.popsection\n");
#endif

static void steps(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        catches(SIGUSR1);
        ((void (*)(void))stepped_code)();
        raise(SIGUSR1);
        leave(8);
    }
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    for (int i = 0; i < 7; i++) {
        resumed("step", ptrace(SINGLESTEP, pid, 0, 0), pid);
        struct regs regs = registers(pid);
        number("offset", (sword)(regs.ip - (word)stepped_code));
        number("trap flag", (regs.flags >> 8) & 1);
#ifdef __x86_64__
        // `syscall` は RFLAGS を R11 に置く。追う側の TF はそこに残らない。
        number("saved trap flag", (regs.r11 >> 8) & 1);
#endif
        struct information told;
        ptrace(GETSIGINFO, pid, 0, (word)&told);
        number("code", told.code);
    }
    // 関数へ配るシグナルの注ぎ込みは、関数の最初の命令の前で止まる。
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    ptrace(SINGLESTEP, pid, 0, SIGUSR1);
    waited(pid);
    struct regs regs = registers(pid);
    number("in handler", regs.ip == (word)handler);
    struct information told;
    ptrace(GETSIGINFO, pid, 0, (word)&told);
    number("code", told.code);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

static void faults(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        *(volatile int *)8 = 1;
        leave(1);
    }
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    struct information told;
    ptrace(GETSIGINFO, pid, 0, (word)&told);
    number("signo", told.signo);
    number("code", told.code);
    number("address", told.fields[0]);
    // 配らずに再開すると、同じ命令がもう一度失敗する。
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    ptrace(CONT, pid, 0, 11);
    waited(pid);
}

static void interrupted(void) {
    int link[2];
    call3(CALL_PIPE, (word)link, 0, 0);
    sword pid = stopped_child();
    if (pid == 0) {
        char byte = 0;
        number("read", call3(SYS_read, (word)link[0], (word)&byte, 1));
        number("byte", byte);
        struct { sword seconds, nanoseconds; } span = { 0, 30000000 };
        number("slept", call3(CALL_NANOSLEEP, (word)&span, 0, 0));
        leave(2);
    }
    // read の入りで止まっている間にシグナルを残すと、呼び出しは中断されて、やり直せる形で止まる。
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    call3(CALL_KILL, (word)pid, SIGUSR1, 0);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    show(pid);
    call3(SYS_write, (word)link[1], (word)"q", 1);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    show(pid);
    // write を二つ越えて nanosleep の入りまで進む。
    for (;;) {
        ptrace(SYSCALL, pid, 0, 0);
        waited(pid);
        if (registers(pid).orig_ax == CALL_NANOSLEEP) break;
    }
    call3(CALL_KILL, (word)pid, SIGUSR1, 0);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    show(pid);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    show(pid);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    show(pid);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    show(pid);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

static void waits(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        raise(SIGUSR1);
        leave(3);
    }
    ptrace(CONT, pid, 0, 0);
    int told[32] = { 0 };
    number("waitid", call5(CALL_WAITID, P_PID, (word)pid, (word)told, WEXITED | WNOWAIT, 0));
    number("signo", told[0]);
    number("code", told[2]);
    number("status", told[WAITID_STATUS]);
    number("kept", call5(CALL_WAITID, P_PID, (word)pid, (word)told, WEXITED | WNOWAIT, 0));
    number("code", told[2]);
    waited(pid);
    int status = -1;
    number("told once", call4(CALL_WAIT4, (word)pid, (word)&status, WNOHANG, 0));
    number("untraced", call4(CALL_WAIT4, (word)pid, (word)&status, WNOHANG | WUNTRACED, 0));
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

// 子の /proc の status か stat から、行を書き出す。
static void described(sword pid) {
    char path[32] = "/proc/";
    int used = 6;
    char digits[12];
    int count = 0;
    sword left = pid;
    do digits[count++] = (char)('0' + left % 10); while (left /= 10);
    while (count) path[used++] = digits[--count];
    for (const char *name = "/status"; *name; name++) path[used++] = *name;
    path[used] = 0;
    char contents[4096];
    sword file = call3(SYS_open, (word)path, 0, 0);
    sword size = call3(SYS_read, (word)file, (word)contents, sizeof contents - 1);
    call3(SYS_close, (word)file, 0, 0);
    contents[size > 0 ? size : 0] = 0;
    sword own = me();
    for (char *line = contents; *line;) {
        char *end = line;
        while (*end && *end != '\n') end++;
        if (line[0] == 'S' && line[1] == 't' && line[2] == 'a' && line[3] == 't') put(line, (word)(end - line + 1));
        if (line[0] == 'T' && line[1] == 'r' && line[2] == 'a') {
            sword tracer = 0;
            for (char *at = line; at < end; at++) if (*at >= '0' && *at <= '9') tracer = tracer * 10 + (*at - '0');
            number("tracer is me", tracer == own);
            number("tracer is none", tracer == 0);
        }
        line = *end ? end + 1 : end;
    }
}

static void leaving(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        raise(SIGUSR2);
        leave(1);
    }
    described(pid);
    resumed("kill", ptrace(KILL, pid, 0, 0), pid);
    pid = stopped_child();
    if (pid == 0) {
        number("detached runs", 1);
        leave(2);
    }
    resumed("detach", ptrace(DETACH, pid, 0, 0), pid);
    pid = stopped_child();
    if (pid == 0) {
        leave(2);
    }
    resumed("detach with", ptrace(DETACH, pid, 0, SIGUSR2), pid);
    pid = stopped_child();
    if (pid == 0) {
        number("skipped", call3(SYS_getppid, 0, 0, 0));
        leave(2);
    }
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    struct regs regs = registers(pid);
    // 入りで番号を替えてから追うのをやめても、替えた番号が使われる。
    regs.orig_ax = (word)-1, regs.ax = 55;
    ptrace(SETREGS, pid, 0, (word)&regs);
    ptrace(DETACH, pid, 0, 0);
    waited(pid);
    pid = stopped_child();
    if (pid == 0) {
        raise(SIGCONT);
        leave(2);
    }
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(pid);
}

// 追う側が終わるときの、追われる側の行く末。孫が書く文字を、パイプで受ける。
static void orphaned(word options, int consumed) {
    int link[2];
    call3(CALL_PIPE, (word)link, 0, 0);
    sword tracer = fork_process();
    if (tracer == 0) {
        sword pid = fork_process();
        if (pid == 0) {
            call3(SYS_close, (word)link[0], 0, 0);
            traced();
            raise(consumed ? SIGSTOP : SIGUSR2);
            call3(SYS_write, (word)link[1], (word)"r", 1);
            leave(0);
        }
        // 停止を待って受け取らなければ、止めたシグナルは追う側が終わった後で配られる。
        int status = 0;
        if (consumed) {
            waited(pid);
            ptrace(SETOPTIONS, pid, 0, options);
        } else {
            call5(CALL_WAITID, P_PID, (word)pid, (word)&status, WEXITED | WNOWAIT, 0);
        }
        leave(0);
    }
    call3(SYS_close, (word)link[1], 0, 0);
    waited(tracer);
    char byte = '-';
    number("read", call3(SYS_read, (word)link[0], (word)&byte, 1));
    number("byte", byte);
}

static void gone(void) {
    orphaned(0, 1);
    orphaned(0, 0);
    orphaned(EXITKILL, 1);
}

static void executing(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        char *arguments[] = { "ptrace", "nothing", 0 };
        char *environment[] = { 0 };
        call3(CALL_EXECVE, (word)"/proc/self/exe", (word)arguments, (word)environment);
        leave(1);
    }
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    show(pid);
    struct information told;
    ptrace(GETSIGINFO, pid, 0, (word)&told);
    number("code", told.code);
    number("sender", told.fields[0] == pid);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

enum { PR_SET_DUMPABLE = 4, PR_SET_PTRACER = 0x59616d61 };
// CLONE_VM | CLONE_FS | CLONE_FILES | CLONE_SIGHAND | CLONE_THREAD | CLONE_SYSVSEM。
enum { THREAD_FLAGS = 0x50f00 };

static void nap(void) {
    struct { sword seconds, nanoseconds; } span = { 0, 20000000 };
    call3(CALL_NANOSLEEP, (word)&span, 0, 0);
}

static void send(int *link) { call3(SYS_write, (word)link[1], (word)"x", 1); }
static void receive(int *link) {
    char byte;
    call3(SYS_read, (word)link[0], (word)&byte, 1);
}

// 番号そのものは比べられないので、送り主は「無いか」と「process か」を書く。
static void report(sword pid, sword process) {
    struct information told;
    memset(&told, 0, sizeof told);
    sword answer = ptrace(GETSIGINFO, pid, 0, (word)&told);
    number("siginfo", answer);
    if (answer == 0) {
        number("signo", told.signo);
        number("code", told.code);
        number("unsent", told.fields[0] == 0);
        number("sender", told.fields[0] == process);
    }
}

static void attaching(void) {
    int link[2];
    call3(CALL_PIPE, (word)link, 0, 0);
    number("self", ptrace(ATTACH, me(), 0, 0));
    number("nobody", ptrace(ATTACH, 4000000, 0, 0));
    sword pid = fork_process();
    if (pid == 0) {
        receive(link);
        leave(4);
    }
    number("attach", ptrace(ATTACH, pid, 0, 0));
    waited(pid);
    report(pid, pid);
    number("twice", ptrace(ATTACH, pid, 0, 0));
    send(link);
    number("cont", ptrace(CONT, pid, 0, 0));
    waited(pid);
    // ジョブ制御で止まっている相手には、先にグループの停止が見える。
    pid = fork_process();
    if (pid == 0) {
        raise(SIGSTOP);
        leave(6);
    }
    int status = -1;
    call4(CALL_WAIT4, (word)pid, (word)&status, WUNTRACED, 0);
    number("stopped", status);
    number("attach stopped", ptrace(ATTACH, pid, 0, 0));
    waited(pid);
    report(pid, pid);
    number("cont", ptrace(CONT, pid, 0, 0));
    waited(pid);
    report(pid, pid);
    number("cont", ptrace(CONT, pid, 0, 0));
    waited(pid);
    // 追うのをやめると、相手は走り続ける。
    pid = fork_process();
    if (pid == 0) {
        receive(link);
        leave(2);
    }
    ptrace(ATTACH, pid, 0, 0);
    waited(pid);
    number("detach", ptrace(DETACH, pid, 0, 0));
    send(link);
    waited(pid);
}

// 子でない相手を追う。終わりは、追う側が受け取ってから親に見える。
static void siblings(void) {
    int go[2], attached[2], release[2], done[2];
    call3(CALL_PIPE, (word)go, 0, 0);
    call3(CALL_PIPE, (word)attached, 0, 0);
    call3(CALL_PIPE, (word)release, 0, 0);
    call3(CALL_PIPE, (word)done, 0, 0);
    sword target = fork_process();
    if (target == 0) {
        call3(SYS_prctl, PR_SET_PTRACER, (word)-1, 0);
        send(release);
        receive(go);
        leave(7);
    }
    receive(release);
    sword tracer = fork_process();
    if (tracer == 0) {
        number("attach", ptrace(ATTACH, target, 0, 0));
        waited(target);
        report(target, target);
        number("cont", ptrace(CONT, target, 0, 0));
        send(attached);
        waited(target);
        number("gone", ptrace(CONT, target, 0, 0));
        int status = -1;
        number("again", call4(CALL_WAIT4, (word)target, (word)&status, 0, 0));
        send(done);
        leave(0);
    }
    receive(attached);
    int status = -1;
    number("parent sees", call4(CALL_WAIT4, (word)target, (word)&status, WNOHANG | WUNTRACED, 0));
    number("parent asks", ptrace(CONT, target, 0, 0));
    send(go);
    receive(done);
    waited(target);
    waited(tracer);
    // 追う側が受け取らずに終わると、親が受け取る。
    target = fork_process();
    if (target == 0) {
        call3(SYS_prctl, PR_SET_PTRACER, (word)-1, 0);
        send(release);
        receive(go);
        leave(8);
    }
    receive(release);
    tracer = fork_process();
    if (tracer == 0) {
        ptrace(ATTACH, target, 0, 0);
        waited(target);
        ptrace(CONT, target, 0, 0);
        send(go);
        nap();
        leave(0);
    }
    waited(tracer);
    waited(target);
    // 読ませない相手は追えない (特権があれば追える)。
    target = fork_process();
    if (target == 0) {
        call3(SYS_prctl, PR_SET_PTRACER, (word)-1, 0);
        call3(SYS_prctl, PR_SET_DUMPABLE, 0, 0);
        send(release);
        receive(go);
        leave(9);
    }
    receive(release);
    tracer = fork_process();
    if (tracer == 0) {
        number("hidden", ptrace(ATTACH, target, 0, 0));
        leave(0);
    }
    waited(tracer);
    send(go);
    waited(target);
}

static __attribute__((aligned(16))) char second_stack[16384];
static int thread_link[2], thread_go[2];
static volatile int thread_traceme;

static void second(void) {
    sword own = call3(SYS_gettid, 0, 0, 0);
    if (thread_traceme) {
        ptrace(TRACEME, 0, 0, 0);
        call3(SYS_write, (word)thread_link[1], (word)&own, sizeof own);
        call3(CALL_TGKILL, (word)me(), (word)own, SIGUSR1);
    } else {
        call3(SYS_write, (word)thread_link[1], (word)&own, sizeof own);
    }
    receive(thread_go);
    call3(SYS_exit, 3, 0, 0);
}

static sword spawn(void (*function)(void)) {
    sword result;
#ifdef __x86_64__
    register word child_tid __asm__("r10") = 0;
    register word local __asm__("r8") = 0;
    __asm__ volatile("syscall\n test %%rax, %%rax\n jnz 1f\n call *%%rbx\n1:" : "=a"(result)
        : "0"((word)CALL_CLONE), "D"((word)THREAD_FLAGS), "S"(second_stack + sizeof second_stack), "d"(0), "b"(function), "r"(child_tid), "r"(local) : "rcx", "r11", "memory");
#else
    __asm__ volatile("int $0x80\n test %%eax, %%eax\n jnz 1f\n call *%%esi\n1:" : "=a"(result)
        : "0"((word)CALL_CLONE), "b"((word)THREAD_FLAGS), "c"(second_stack + sizeof second_stack), "d"(0), "S"(function), "D"(0) : "memory");
#endif
    return result;
}

// 二つ目のスレッドのある子を作り、そのスレッドの番号を受け取る。
static sword threaded(sword *thread) {
    sword pid = fork_process();
    if (pid == 0) {
        spawn(second);
        for (;;) nap();
    }
    call3(SYS_read, (word)thread_link[0], (word)thread, sizeof *thread);
    return pid;
}

static void threads(void) {
    call3(CALL_PIPE, (word)thread_link, 0, 0);
    call3(CALL_PIPE, (word)thread_go, 0, 0);
    sword thread = 0;
    // 長でないスレッドだけを追える。終われば、追う側がそのスレッドの番号で受け取る。
    sword pid = threaded(&thread);
    number("attach", ptrace(ATTACH, thread, 0, 0));
    waited(thread);
    report(thread, pid);
    number("cont", ptrace(CONT, thread, 0, 0));
    send(thread_go);
    waited(thread);
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(pid);
    // グループの停止には、追われているスレッドも加わる。
    pid = threaded(&thread);
    ptrace(ATTACH, thread, 0, 0);
    waited(thread);
    ptrace(CONT, thread, 0, 0);
    // (どのスレッドが受け取るかが決まるように、長のスレッドを指す)
    call3(CALL_TGKILL, (word)pid, (word)pid, SIGSTOP);
    waited(thread);
    report(thread, pid);
    int status = -1;
    call4(CALL_WAIT4, (word)pid, (word)&status, WUNTRACED, 0);
    number("process", status);
    number("cont", ptrace(CONT, thread, 0, 0));
    call3(CALL_KILL, (word)pid, SIGCONT, 0);
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(thread);
    waited(pid);
    // 長でないスレッドの PTRACE_TRACEME は、親が追う。
    thread_traceme = 1;
    pid = threaded(&thread);
    waited(thread);
    report(thread, pid);
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(thread);
    waited(pid);
}

static volatile int child_code, child_status;
static void child_handler(int signal, struct information *told, void *context) {
    (void)signal, (void)context;
    child_code = told->code;
    child_status = told->fields[2];
}

// 追う側の受け取った SIGCHLD を書く。`pid` の停止はまだ受け取らずにおく。
static void announced(sword pid) {
    // (本物では、停止が見えてから知らせが届くことがある。wait4 が停止を受け取ると停止の番号が消え、後の知らせの si_status が 0 になるので、受け取る前に待つ)
    int told[32] = { 0 };
    call5(CALL_WAITID, P_PID, (word)pid, (word)told, WUNTRACED | WNOWAIT, 0);
    nap();
    number("child code", child_code);
    number("child status", child_status);
    child_code = child_status = 0;
}

static void waited_now(sword pid) {
    int status = -1;
    nap();
    number("now", call4(CALL_WAIT4, (word)pid, (word)&status, WNOHANG, 0) == pid);
}

static void event(sword pid) {
    report(pid, pid);
    word message = 99;
    ptrace(GETEVENTMSG, pid, 0, (word)&message);
    number("message", (sword)message);
}

static void seizing(void) {
    struct { void (*handler)(int, struct information *, void *); word flags; void (*restorer)(void); word mask[2]; } action = { child_handler, 0x14000004, restorer, { 0, 0 } };
    call4(SYS_rt_sigaction, SIGCHLD, (word)&action, 0, 8);
    number("self", ptrace(SEIZE, me(), 0, 0));
    number("nobody", ptrace(SEIZE, 4000000, 0, 0));
    sword pid = fork_process();
    if (pid == 0) {
        for (;;) nap();
    }
    nap();
    number("address", ptrace(SEIZE, pid, 1, 0));
    number("options", ptrace(SEIZE, pid, 0, 0x1000000));
    number("untraced", ptrace(INTERRUPT, pid, 0, 0));
    number("seize", ptrace(SEIZE, pid, 0, TRACESYSGOOD));
    number("twice", ptrace(SEIZE, pid, 0, 0));
    waited_now(pid);
    number("cont running", ptrace(CONT, pid, 0, 0));
    number("interrupt", ptrace(INTERRUPT, pid, 0, 0));
    announced(pid);
    waited(pid);
    event(pid);
    // 止まっている間の割り込みは、再開した後にもう一度止める。
    number("interrupt stopped", ptrace(INTERRUPT, pid, 0, 0));
    number("cont", ptrace(CONT, pid, 0, 0));
    waited(pid);
    number("cont", ptrace(CONT, pid, 0, 0));
    call3(CALL_KILL, (word)pid, SIGSTOP, 0);
    announced(pid);
    waited(pid);
    event(pid);
    number("listen at signal", ptrace(LISTEN, pid, 0, 0));
    number("cont stop", ptrace(CONT, pid, 0, SIGSTOP));
    announced(pid);
    waited(pid);
    event(pid);
    int told[32] = { 0 };
    number("listen", ptrace(LISTEN, pid, 0, 0));
    waited_now(pid);
    word space = 0;
    number("peek listening", ptrace(PEEKDATA, pid, (word)&space, (word)&space));
    number("detach listening", ptrace(DETACH, pid, 0, 0));
    number("interrupt listening", ptrace(INTERRUPT, pid, 0, 0));
    number("waitid", call5(CALL_WAITID, P_PID, (word)pid, (word)told, 2 | WNOWAIT, 0));
    number("code", told[2]);
    number("status", told[WAITID_STATUS]);
    waited(pid);
    number("listen", ptrace(LISTEN, pid, 0, 0));
    call3(CALL_KILL, (word)pid, SIGCONT, 0);
    waited(pid);
    event(pid);
    number("cont", ptrace(CONT, pid, 0, 0));
    waited(pid);
    report(pid, me());
    number("cont", ptrace(CONT, pid, 0, 0));
    number("interrupt", ptrace(INTERRUPT, pid, 0, 0));
    waited(pid);
    number("detach", ptrace(DETACH, pid, 0, 0));
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(pid);
    // ATTACH で追う相手に INTERRUPT と LISTEN は使えない。
    pid = fork_process();
    if (pid == 0) {
        for (;;) nap();
    }
    ptrace(ATTACH, pid, 0, 0);
    waited(pid);
    number("interrupt attached", ptrace(INTERRUPT, pid, 0, 0));
    number("listen attached", ptrace(LISTEN, pid, 0, 0));
    ptrace(KILL, pid, 0, 0);
    waited(pid);
}

enum { TRACEFORK = 2, TRACEVFORK = 4, TRACECLONE = 8, TRACEEXEC = 16, TRACEVFORKDONE = 32, ALL_EVENTS = 62, ANY_KIND = 0x40000000 };
enum { CLONE_PTRACE = 0x2000, CLONE_VFORK = 0x4000, CLONE_UNTRACED = 0x800000 };

// 停止の様子、原因、出来事の値が子の番号か、レジスタ。返すのは値。
static sword happened(sword pid, int status_of, word expected) {
    (void)status_of;
    report(pid, pid);
    word message = 0;
    ptrace(GETEVENTMSG, pid, 0, (word)&message);
    number("message is expected", message == expected);
    struct regs regs = registers(pid);
    number("orig", (sword)regs.orig_ax);
    number("ax", (sword)regs.ax);
    return (sword)message;
}

// 作られた子の最初の停止を受け取り、終わりまで進めて受け取る。
static void born(sword child) {
    int status = -1;
    sword got = call4(CALL_WAIT4, (word)child, (word)&status, ANY_KIND, 0);
    number("born", got == child);
    number("status", status);
    report(child, child);
    struct regs regs = registers(child);
    number("orig", (sword)regs.orig_ax);
    number("ax", (sword)regs.ax);
    number("cont", ptrace(CONT, child, 0, 0));
    got = call4(CALL_WAIT4, (word)child, (word)&status, ANY_KIND, 0);
    number("ended", got == child);
    number("status", status);
}

// 親を終わりまで進める。子の終了の SIGCHLD の停止は知らせる。
static void finish(sword pid) {
    for (int i = 0; i < 8; i++) {
        sword answer = ptrace(CONT, pid, 0, 0);
        int status = waited(pid);
        // (再開した親の書く行と順番を競わないように、止まった後で書く)
        number("cont", answer);
        if ((status & 0xff) != 0x7f) return;
    }
}

static sword raw_clone(word flags) { return call5(CALL_CLONE, flags, 0, 0, 0, 0); }

// `flags` で子を作り、親は子を待って終わる。
static void parent_of(word flags) {
    sword child = raw_clone(flags);
    if (child == 0) leave(3);
    int status = 0;
    call4(CALL_WAIT4, (word)child, (word)&status, ANY_KIND, 0);
    number("collected", status);
    leave(0);
}

// 子を待って、その終了コードで終わる (何も書かないので、追う側の行と順番を競わない)。
static void quiet_parent_of(word flags) {
    sword child = raw_clone(flags);
    if (child == 0) leave(3);
    int status = 0;
    call4(CALL_WAIT4, (word)child, (word)&status, ANY_KIND, 0);
    leave(status >> 8);
}

static void forked(word options, word flags) {
    sword pid = stopped_child();
    if (pid == 0) parent_of(flags);
    number("options", ptrace(SETOPTIONS, pid, 0, options));
    ptrace(CONT, pid, 0, 0);
    int status = waited(pid);
    if (status >> 16) {
        word message = 0;
        ptrace(GETEVENTMSG, pid, 0, (word)&message);
        happened(pid, status, message);
        number("child is new", (sword)message > 0 && (sword)message != pid);
        born((sword)message);
    }
    finish(pid);
}

static void followed(void) {
    forked(ALL_EVENTS | TRACESYSGOOD, SIGCHLD);
    forked(0, SIGCHLD);
    forked(TRACEFORK, SIGCHLD | CLONE_UNTRACED);
    forked(TRACECLONE | TRACEVFORK, SIGCHLD);
    // CLONE_PTRACE は、知らせが無くても子を追う。
    sword pid = stopped_child();
    if (pid == 0) parent_of(SIGCHLD | CLONE_PTRACE);
    ptrace(CONT, pid, 0, 0);
    int status = -1;
    sword got = call4(CALL_WAIT4, (word)-1, (word)&status, ANY_KIND, 0);
    number("child first", got > 0 && got != pid);
    number("status", status);
    report(got, got);
    ptrace(CONT, got, 0, 0);
    call4(CALL_WAIT4, (word)got, (word)&status, ANY_KIND, 0);
    number("status", status);
    waited(pid);
    finish(pid);
    // vfork の親は、子がメモリを手放すまで待ってから、終わりの知らせで止まる。
    pid = stopped_child();
    if (pid == 0) parent_of(SIGCHLD | CLONE_VFORK);
    ptrace(SETOPTIONS, pid, 0, TRACEVFORK | TRACEVFORKDONE);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    word message = 0;
    ptrace(GETEVENTMSG, pid, 0, (word)&message);
    happened(pid, 0, message);
    number("cont", ptrace(CONT, pid, 0, 0));
    waited_now(pid);
    born((sword)message);
    waited(pid);
    happened(pid, 0, message);
    finish(pid);
    // 終わりの知らせだけを頼めば、子は追わない。
    pid = stopped_child();
    if (pid == 0) parent_of(SIGCHLD | CLONE_VFORK);
    ptrace(SETOPTIONS, pid, 0, TRACEVFORKDONE);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    ptrace(GETEVENTMSG, pid, 0, (word)&message);
    happened(pid, 0, message);
    finish(pid);
    // 出来事で止まった vfork の親は、放しても子を待ってから戻り、終わらせることもできる。
    for (int killed = 0; killed < 2; killed++) {
        pid = stopped_child();
        if (pid == 0) quiet_parent_of(SIGCHLD | CLONE_VFORK);
        ptrace(SETOPTIONS, pid, 0, TRACEVFORK);
        ptrace(CONT, pid, 0, 0);
        waited(pid);
        ptrace(GETEVENTMSG, pid, 0, (word)&message);
        if (killed) call3(CALL_KILL, (word)pid, SIGKILL, 0);
        else number("detach", ptrace(DETACH, pid, 0, 0));
        if (killed) waited(pid);
        else waited_now(pid);
        born((sword)message);
        if (!killed) waited(pid);
    }
    // PTRACE_SYSCALL では、入り、出来事、出の順。
    pid = stopped_child();
    if (pid == 0) parent_of(SIGCHLD);
    ptrace(SETOPTIONS, pid, 0, TRACEFORK | TRACESYSGOOD);
    for (int i = 0; i < 3; i++) {
        ptrace(SYSCALL, pid, 0, 0);
        status = waited(pid);
        struct regs regs = registers(pid);
        number("orig", (sword)regs.orig_ax);
        number("entering", (sword)regs.ax == -38);
        if (status >> 16) ptrace(GETEVENTMSG, pid, 0, (word)&message);
    }
    born((sword)message);
    ptrace(KILL, pid, 0, 0);
    waited(pid);
}

static void threaded_event(void) {
    call3(CALL_PIPE, (word)thread_link, 0, 0);
    call3(CALL_PIPE, (word)thread_go, 0, 0);
    sword pid = stopped_child();
    if (pid == 0) {
        spawn(second);
        sword own = 0;
        receive(thread_link);
        (void)own;
        send(thread_go);
        nap();
        leave(0);
    }
    ptrace(SETOPTIONS, pid, 0, TRACECLONE);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
    word message = 0;
    ptrace(GETEVENTMSG, pid, 0, (word)&message);
    happened(pid, 0, message);
    sword thread = (sword)message;
    int status = -1;
    number("born", call4(CALL_WAIT4, (word)thread, (word)&status, ANY_KIND, 0) == thread);
    number("status", status);
    report(thread, thread);
    ptrace(CONT, thread, 0, 0);
    ptrace(CONT, pid, 0, 0);
    call4(CALL_WAIT4, (word)thread, (word)&status, ANY_KIND, 0);
    number("status", status);
    waited(pid);
}

// PTRACE_SEIZE で追う親の子は、PTRACE_EVENT_STOP で始まる。
static void seized_fork(void) {
    int link[2];
    call3(CALL_PIPE, (word)link, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        receive(link);
        parent_of(SIGCHLD);
    }
    number("seize", ptrace(SEIZE, pid, 0, TRACEFORK));
    send(link);
    waited(pid);
    word message = 0;
    ptrace(GETEVENTMSG, pid, 0, (word)&message);
    happened(pid, 0, message);
    born((sword)message);
    finish(pid);
}

// 新しいプログラムの知らせ。TRACEEXEC が無ければ SIGTRAP で、SEIZE では何も無い。
static void replaced(word options, int seize) {
    int link[2];
    call3(CALL_PIPE, (word)link, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        if (!seize) traced(), raise(SIGSTOP);
        else receive(link);
        char *arguments[] = { "ptrace", "nothing", 0 };
        char *environment[] = { 0 };
        call3(CALL_EXECVE, (word)"/proc/self/exe", (word)arguments, (word)environment);
        leave(1);
    }
    if (seize) {
        number("seize", ptrace(SEIZE, pid, 0, options));
        send(link);
    } else {
        waited(pid);
        ptrace(SETOPTIONS, pid, 0, options);
        ptrace(CONT, pid, 0, 0);
    }
    int status = waited(pid);
    if ((status & 0xff) == 0x7f) {
        happened(pid, status, (word)pid);
        number("cont", ptrace(CONT, pid, 0, 0));
        waited(pid);
    }
}

static void executed(void) {
    replaced(TRACEEXEC, 0);
    replaced(0, 0);
    replaced(TRACEEXEC, 1);
    replaced(0, 1);
}

enum { GETREGSET = 0x4204, SETREGSET = 0x4205, GET_SYSCALL_INFO = 0x420e, NT_PRSTATUS = 1 };

struct vector {
    void *base;
    word length;
};

// 呼び出しの様子の、番地に依らない欄を書く。
static void inquired(sword pid, word room) {
    unsigned char bytes[96];
    memset(bytes, 0xee, sizeof bytes);
    sword answer = ptrace(GET_SYSCALL_INFO, pid, room, (word)bytes);
    number("info", answer);
    number("operation", bytes[0]);
    number("padding", bytes[1]);
    number("arch", *(u32 *)(bytes + 4));
    struct regs regs = registers(pid);
    number("instruction", *(word *)(bytes + 8) == regs.ip);
    number("stack", *(word *)(bytes + 16) == regs.sp);
    if (bytes[0] == 1) {
        number("number", *(sword *)(bytes + 24));
        number("high", *(int *)(bytes + 28));
        number("first", *(word *)(bytes + 32) == regs.ARGUMENT1);
        number("second", *(word *)(bytes + 40) == regs.ARGUMENT2);
        number("sixth", *(word *)(bytes + 72) == regs.ARGUMENT6);
    }
    if (bytes[0] == 2) {
        number("value", *(sword *)(bytes + 24));
        number("high", *(int *)(bytes + 28));
        number("error", bytes[32]);
    }
    number("beyond", bytes[room < 95 ? room : 95]);
}

static void inquiries(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        call3(SYS_close, 1000, 0, 0);
        call3(SYS_write, (word)-1, 0, 0);
        leave(call3(SYS_getppid, 0, 0, 0) == 7 ? 7 : 2);
    }
    // シグナルの停止と、印の無いシステムコールの停止は、様子が無い。
    inquired(pid, 96);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    inquired(pid, 96);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    number("options", ptrace(SETOPTIONS, pid, 0, TRACESYSGOOD));
    for (int i = 0; i < 2; i++) {
        ptrace(SYSCALL, pid, 0, 0);
        waited(pid);
        inquired(pid, 96);
    }
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    inquired(pid, 24);
    inquired(pid, 0);
    number("nowhere", ptrace(GET_SYSCALL_INFO, pid, 96, 0));
    struct regs regs = { 0 }, plain = registers(pid);
    struct vector vector = { &regs, sizeof regs + 8 };
    number("regset", ptrace(GETREGSET, pid, NT_PRSTATUS, (word)&vector));
    number("length", vector.length);
    number("same", regs.orig_ax == plain.orig_ax && regs.ip == plain.ip && regs.sp == plain.sp && regs.bx == plain.bx);
    memset(&regs, 0xee, sizeof regs);
    vector.length = 2 * sizeof(word);
    number("part", ptrace(GETREGSET, pid, NT_PRSTATUS, (word)&vector));
    number("length", vector.length);
    number("first", regs.WORD0 == plain.WORD0 && regs.WORD1 == plain.WORD1);
    number("rest", (sword)regs.WORD2);
    vector.length = 6;
    number("uneven", ptrace(GETREGSET, pid, NT_PRSTATUS, (word)&vector));
    number("length", vector.length);
    vector.length = 8;
    number("unknown", ptrace(GETREGSET, pid, 0x1234, (word)&vector));
    number("no vector", ptrace(GETREGSET, pid, NT_PRSTATUS, 0));
    vector.base = 0;
    number("no room", ptrace(GETREGSET, pid, NT_PRSTATUS, (word)&vector));
    number("length", vector.length);
    // 先頭の 2 語だけを替える。
    word words[2] = { 11, 22 };
    vector.base = words, vector.length = sizeof words;
    number("set", ptrace(SETREGSET, pid, NT_PRSTATUS, (word)&vector));
    regs = registers(pid);
    number("zeroth", regs.WORD0);
    number("next", regs.WORD1);
    number("third", regs.WORD2 == plain.WORD2);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

// x87 に 1.0 と pi、XMM1 に 5 を積んで SIGSTOP で止まる子を作り、再開されたら値を書く。
static sword stopped_child_with_floats(void) {
    sword pid = fork_process();
    if (pid == 0) {
        traced();
        int five = 5;
        __asm__ volatile("fldpi\n fld1\n movd %0, %%xmm1" : : "r"(five) : "xmm1");
        raise(SIGSTOP);
        int first, moved;
        __asm__ volatile("fistpl %0\n movd %%xmm2, %1\n fstp %%st(0)" : "=m"(first), "=r"(moved));
        number("first", first);
        number("moved", moved);
        leave(0);
    }
    waited(pid);
    return pid;
}

enum { GETFPREGS = 14, SETFPREGS = 15, GETFPXREGS = 18, SETFPXREGS = 19, NT_PRFPREG = 2, NT_PRXFPREG = 0x46e62b7f };

struct fsave { u32 control, status, tags, instruction, code, data, selector; unsigned char stack[80]; };

static unsigned char extended[512] __attribute__((aligned(16)));

#ifndef __x86_64__
static void floats(const struct fsave *f) {
    number("control", (sword)f->control);
    number("status", (sword)f->status);
    number("tags", (sword)f->tags);
    number("code", (sword)f->code);
    number("selector", (sword)f->selector);
    number("first", *(const sword *)f->stack);
    number("first high", *(const sword *)(f->stack + 4));
    number("first exponent", *(const unsigned short *)(f->stack + 8));
    number("second", *(const sword *)(f->stack + 10));
}
#endif

static void expanded(void) {
    number("control", *(unsigned short *)extended);
    number("status", *(unsigned short *)(extended + 2));
    number("abridged", extended[4]);
    number("mxcsr", *(int *)(extended + 24));
    number("mask", *(unsigned short *)(extended + 28));
    number("first", *(int *)(extended + 32));
    number("xmm1", *(int *)(extended + 160 + 16));
    number("xmm2", *(int *)(extended + 160 + 32));
    int clear = 1;
    for (int i = 288; i < 416; i++) clear &= extended[i] == 0;
    number("rest", clear);
}

#ifndef __x86_64__
static void floating(void) {
    sword pid = stopped_child_with_floats();
    if (pid == 0) return;
    struct fsave saved;
    memset(&saved, 0, sizeof saved);
    number("get", ptrace(GETFPREGS, pid, 0, (word)&saved));
    floats(&saved);
    number("bad", ptrace(GETFPREGS, pid, 0, 0));
    number("get extended", ptrace(GETFPXREGS, pid, 0, (word)extended));
    expanded();
    struct vector vector = { extended, 0 };
    vector.length = 600;
    number("regset", ptrace(GETREGSET, pid, NT_PRXFPREG, (word)&vector));
    number("length", vector.length);
    vector.length = 32;
    number("part", ptrace(GETREGSET, pid, NT_PRXFPREG, (word)&vector));
    number("length", vector.length);
    vector.length = 30;
    number("uneven", ptrace(GETREGSET, pid, NT_PRXFPREG, (word)&vector));
    memset(&saved, 0xee, sizeof saved);
    vector.base = &saved, vector.length = 200;
    number("float set", ptrace(GETREGSET, pid, NT_PRFPREG, (word)&vector));
    number("length", vector.length);
    floats(&saved);
    vector.length = 28;
    number("short", ptrace(SETREGSET, pid, NT_PRFPREG, (word)&vector));
    vector.base = extended, vector.length = 160;
    number("short extended", ptrace(SETREGSET, pid, NT_PRXFPREG, (word)&vector));
    // 予約のビットのある MXCSR は置けない。
    *(word *)(extended + 24) = 0x10000;
    number("reserved", ptrace(SETFPXREGS, pid, 0, (word)extended));
    *(word *)(extended + 24) = 0x3f80;
    *(word *)(extended + 160 + 32) = 1234;
    number("set extended", ptrace(SETFPXREGS, pid, 0, (word)extended));
    ptrace(GETFPXREGS, pid, 0, (word)extended);
    expanded();
    // 一つ目のレジスタを 2.0 にする。
    ptrace(GETFPREGS, pid, 0, (word)&saved);
    *(word *)saved.stack = 0;
    *(word *)(saved.stack + 4) = 0x80000000;
    *(unsigned short *)(saved.stack + 8) = 0x4000;
    number("set", ptrace(SETFPREGS, pid, 0, (word)&saved));
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}
#else
// x86-64 の FPREGS は FXSAVE の形で、FPXREGS は無い。
static void floating(void) {
    sword pid = stopped_child_with_floats();
    if (pid == 0) return;
    number("get", ptrace(GETFPREGS, pid, 0, (word)extended));
    expanded();
    number("bad", ptrace(GETFPREGS, pid, 0, 0));
    number("no extended", ptrace(GETFPXREGS, pid, 0, (word)extended));
    number("no set extended", ptrace(SETFPXREGS, pid, 0, (word)extended));
    struct vector vector = { extended, 600 };
    number("regset", ptrace(GETREGSET, pid, NT_PRFPREG, (word)&vector));
    number("length", vector.length);
    vector.length = 32;
    number("part", ptrace(GETREGSET, pid, NT_PRFPREG, (word)&vector));
    number("length", vector.length);
    vector.length = 36;
    number("uneven", ptrace(GETREGSET, pid, NT_PRFPREG, (word)&vector));
    vector.length = 160;
    number("short", ptrace(SETREGSET, pid, NT_PRFPREG, (word)&vector));
    number("length", vector.length);
    number("i386 extended", ptrace(GETREGSET, pid, NT_PRXFPREG, (word)&vector));
    // 予約のビットのある MXCSR は置けない。
    *(int *)(extended + 24) = 0x10000;
    number("reserved", ptrace(SETFPREGS, pid, 0, (word)extended));
    *(int *)(extended + 24) = 0x3f80;
    *(int *)(extended + 160 + 32) = 1234;
    number("set", ptrace(SETFPREGS, pid, 0, (word)extended));
    ptrace(GETFPREGS, pid, 0, (word)extended);
    expanded();
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

// `struct user` の欄と、レジスタの置ける値。
static void wide(void) {
    sword pid = stopped_child();
    if (pid == 0) leave(0);
    static const word offsets[] = { 0, 208, 216, 224, 840, 848, 904, 912, 920, 928, 4096, 4 };
    for (word i = 0; i < sizeof offsets / sizeof *offsets; i++) {
        word value = 0x55;
        number("peek", ptrace(PEEKUSER, pid, offsets[i], (word)&value));
        if (offsets[i] >= 216) number("value", (sword)value);
        if (offsets[i] >= 216) number("poke", ptrace(POKEUSER, pid, offsets[i], 0));
    }
    struct regs plain = registers(pid);
    number("cs", plain.cs);
    number("ss", plain.ss);
    number("data", plain.ds + plain.es + plain.fs + plain.gs);
    static const struct { word at, value; } tries[] = {
        { AT(ds), 0x2b }, { AT(ds), 0x10 }, { AT(ds), 1 }, { AT(ds), 3 }, { AT(ds), 0 }, { AT(es), 0x2b }, { AT(fs), 0x63 }, { AT(gs), 0x2b },
        { AT(cs), 0 }, { AT(cs), 0x10 }, { AT(cs), 0x33 }, { AT(ss), 0 }, { AT(ss), 0x2b },
        { AT(fs_base), 0x7fffffffefff }, { AT(fs_base), 0xffff800000000000 }, { AT(gs_base), 0x1000 },
    };
    for (word i = 0; i < sizeof tries / sizeof *tries; i++) {
        struct regs changed = plain, read = { 0 };
        *(word *)((char *)&changed + tries[i].at) = tries[i].value;
        number("set", ptrace(SETREGS, pid, 0, (word)&changed));
        ptrace(GETREGS, pid, 0, (word)&read);
        number("kept", (sword)*(word *)((char *)&read + tries[i].at));
        ptrace(SETREGS, pid, 0, (word)&plain);
    }
    struct regs changed = plain, read = { 0 };
    changed = plain;
    changed.flags = (word)-1;
    number("flags", ptrace(SETREGS, pid, 0, (word)&changed));
    ptrace(GETREGS, pid, 0, (word)&read);
    number("writable", (sword)(read.flags ^ plain.flags));
    ptrace(SETREGS, pid, 0, (word)&plain);
    struct vector vector = { &read, sizeof read };
    number("local", ptrace(GETREGSET, pid, 0x200, (word)&vector));
    number("ports", ptrace(GETREGSET, pid, 0x201, (word)&vector));
    vector.length = 12;
    number("uneven", ptrace(GETREGSET, pid, NT_PRSTATUS, (word)&vector));
    ptrace(KILL, pid, 0, 0);
    waited(pid);
}
#endif

enum { TRACEEXIT = 64 };

// 終了の知らせの停止を書いて、終わりまで進める。
static void parting(sword pid, word data) {
    report(pid, pid);
    word message = 0;
    ptrace(GETEVENTMSG, pid, 0, (word)&message);
    number("message", (sword)message);
    struct regs regs = registers(pid);
    number("orig", (sword)regs.orig_ax);
    number("ax", (sword)regs.ax);
    number("cont", ptrace(CONT, pid, 0, data));
    waited(pid);
}

static sword ending(int how) {
    // (待つ子の呼び出しが決まるように、何も来ないパイプを読ませる)
    int link[2];
    call3(CALL_PIPE, (word)link, 0, 0);
    sword pid = stopped_child();
    if (pid == 0) {
        if (how == 0) leave(7);
        if (how == 1) call3(SYS_exit, 5, 0, 0);
        if (how == 2) raise(15);
        if (how == 3) raise(SIGKILL);
        receive(link);
    }
    ptrace(SETOPTIONS, pid, 0, TRACEEXIT);
    ptrace(CONT, pid, 0, 0);
    return pid;
}

static void exiting(void) {
    // 自分で終わる。
    sword pid = ending(0);
    waited(pid);
    parting(pid, 0);
    pid = ending(1);
    waited(pid);
    // 知らせの停止の番号は使われない。
    parting(pid, SIGKILL);
    // シグナルで終わる相手は、配る停止の後に知らせる。
    pid = ending(2);
    waited(pid);
    ptrace(CONT, pid, 0, 15);
    waited(pid);
    parting(pid, 0);
    // SIGKILL では配る停止が無い。
    pid = ending(3);
    waited(pid);
    parting(pid, 0);
    // 走っている相手と止まっている相手の SIGKILL。
    pid = ending(4);
    nap();
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(pid);
    parting(pid, 0);
    pid = stopped_child();
    if (pid == 0) leave(0);
    ptrace(SETOPTIONS, pid, 0, TRACEEXIT);
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(pid);
    parting(pid, 0);
    // 知らせで止まっている相手を追うのをやめると、そのまま終わる。
    pid = ending(0);
    waited(pid);
    number("detach", ptrace(DETACH, pid, 0, 0));
    waited(pid);
    // PTRACE_SYSCALL では、入りの後に知らせる。
    pid = stopped_child();
    if (pid == 0) leave(3);
    ptrace(SETOPTIONS, pid, 0, TRACEEXIT | TRACESYSGOOD);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    ptrace(SYSCALL, pid, 0, 0);
    waited(pid);
    parting(pid, 0);
}

// 二つのスレッドの子を作り、合図でプロセスを終わらせる。
static sword parted(sword *thread, int *go, int killing) {
    sword pid = fork_process();
    if (pid == 0) {
        spawn(second);
        receive(go);
        if (killing) raise(15);
        leave(4);
    }
    call3(SYS_read, (word)thread_link[0], (word)thread, sizeof *thread);
    return pid;
}

static void seized_exit(sword pid) {
    number("seize", ptrace(SEIZE, pid, 0, TRACEEXIT));
}

static void groups_exiting(void) {
    int go[2];
    call3(CALL_PIPE, (word)go, 0, 0);
    call3(CALL_PIPE, (word)thread_link, 0, 0);
    call3(CALL_PIPE, (word)thread_go, 0, 0);
    // 長とスレッドの両方を追う。プロセスの終わりは、両方が知らせる。
    for (int killing = 0; killing < 2; killing++) {
        sword thread = 0;
        sword pid = parted(&thread, go, killing);
        seized_exit(pid);
        seized_exit(thread);
        send(go);
        if (killing) {
            waited(pid);
            ptrace(CONT, pid, 0, 15);
        }
        waited(thread);
        word message = 0;
        ptrace(GETEVENTMSG, thread, 0, (word)&message);
        number("message", (sword)message);
        waited(pid);
        ptrace(GETEVENTMSG, pid, 0, (word)&message);
        number("message", (sword)message);
        number("cont", ptrace(CONT, thread, 0, 0));
        waited(thread);
        number("cont", ptrace(CONT, pid, 0, 0));
        waited(pid);
    }
    // 長でないスレッドだけを追うとき、その知らせの後にプロセスが終わる。
    sword thread = 0;
    sword pid = parted(&thread, go, 0);
    seized_exit(thread);
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(thread);
    word message = 0;
    ptrace(GETEVENTMSG, thread, 0, (word)&message);
    number("message", (sword)message);
    waited_now(pid);
    number("cont", ptrace(CONT, thread, 0, 0));
    waited(thread);
    waited(pid);
    // 一つのスレッドだけが終わる知らせ。
    pid = threaded(&thread);
    seized_exit(thread);
    send(thread_go);
    waited(thread);
    ptrace(GETEVENTMSG, thread, 0, (word)&message);
    number("message", (sword)message);
    number("cont", ptrace(CONT, thread, 0, 0));
    waited(thread);
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(pid);
}

// 終わりの停止にいる子を残して、追う側が終わる。
static void exit_orphaned(void) {
    for (int killing = 0; killing < 2; killing++) {
        int go[2], ready[2];
        call3(CALL_PIPE, (word)go, 0, 0);
        call3(CALL_PIPE, (word)ready, 0, 0);
        sword pid = fork_process();
        if (pid == 0) {
            // (追う側は兄弟なので、Yama のある機械では追ってよいと告げる)
            call3(SYS_prctl, PR_SET_PTRACER, (word)-1, 0);
            send(ready);
            receive(go);
            leave(6);
        }
        receive(ready);
        sword tracer = fork_process();
        if (tracer == 0) {
            number("seize", ptrace(SEIZE, pid, 0, TRACEEXIT));
            if (killing) call3(CALL_KILL, (word)pid, SIGKILL, 0);
            else send(go);
            waited(pid);
            leave(0);
        }
        waited(tracer);
        waited(pid);
    }
}

// 置けないセレクタで断られる SETREGS は、その手前の欄だけを替える。
static void partial(void) {
    sword pid = stopped_child();
    if (pid == 0) leave(0);
    struct regs plain = registers(pid), changed = plain, read = { 0 };
    changed.bx = 4321, changed.ds = 0x10, changed.es = 0;
    number("partial", ptrace(SETREGS, pid, 0, (word)&changed));
    ptrace(GETREGS, pid, 0, (word)&read);
    number("before", read.bx);
    number("refused", read.ds);
    number("after", read.es);
    ptrace(KILL, pid, 0, 0);
    waited(pid);
}

// 他のプロセスのメモリを、追わずに読み書きする。
struct span {
    word base, length;
};

static sword moved(word call, sword pid, const struct span *local, word locals, const struct span *remote, word remotes, word flags) {
#ifdef __x86_64__
    return call6(call, (word)pid, (word)local, locals, (word)remote, remotes, flags);
#else
    // 6 番目の引数は ebp で渡すので、番号と一緒にメモリから積む。
    const word last[2] = { call, flags };
    sword result;
    __asm__ volatile("push %%ebp\n mov 4(%%eax), %%ebp\n mov (%%eax), %%eax\n int $0x80\n pop %%ebp" : "=a"(result) : "a"(last), "b"(pid), "c"(local), "d"(locals), "S"(remote), "D"(remotes) : "memory");
    return result;
#endif
}

static char shared_text[] = "abcdefgh";
static const char fixed_text[] = "fixed";

static void peers(void) {
    int go[2], ready[2];
    call3(CALL_PIPE, (word)go, 0, 0);
    call3(CALL_PIPE, (word)ready, 0, 0);
    // 2 ページを置いて後ろを外し、前のページの終わりからまたぐ。
    char *page = (char *)map(0, 8192, 3, 0x22, (word)-1);
    call3(SYS_munmap, (word)page + 4096, 4096, 0);
    char *hidden = (char *)map(0, 4096, 0, 0x22, (word)-1);
    page[4092] = 'w', page[4093] = 'x', page[4094] = 'y', page[4095] = 'z';
    sword pid = fork_process();
    if (pid == 0) {
        send(ready);
        receive(go);
        put(shared_text, 8);
        put("\n", 1);
        leave(0);
    }
    receive(ready);
    char got[32];
    memset(got, '.', sizeof got);
    struct span local[3] = { { (word)got, 3 }, { (word)got + 10, 0 }, { (word)got + 16, 16 } };
    struct span remote[3] = { { (word)shared_text, 5 }, { (word)fixed_text, 0 }, { (word)fixed_text, 5 } };
    number("read", moved(CALL_VM_READ, pid, local, 3, remote, 3, 0));
    put(got, sizeof got);
    put("\n", 1);
    number("short local", moved(CALL_VM_READ, pid, local, 1, remote, 3, 0));
    number("self", moved(CALL_VM_READ, me(), local, 1, remote, 1, 0));
    number("flags", moved(CALL_VM_READ, pid, local, 1, remote, 1, 1));
    number("many local", moved(CALL_VM_READ, pid, local, 1025, remote, 1, 0));
    number("many remote", moved(CALL_VM_READ, pid, local, 1, remote, 1025, 0));
    number("bad vector", moved(CALL_VM_READ, pid, (const struct span *)16, 1, remote, 1, 0));
    number("bad remote vector", moved(CALL_VM_READ, pid, local, 1, (const struct span *)16, 1, 0));
    struct span negative = { (word)got, (word)-1 };
    number("negative", moved(CALL_VM_READ, pid, &negative, 1, remote, 1, 0));
    number("negative remote", moved(CALL_VM_READ, pid, local, 1, &negative, 1, 0));
    number("nobody", moved(CALL_VM_READ, 4000000, local, 1, remote, 1, 0));
    struct span nothing = { (word)got, 0 };
    number("nothing local", moved(CALL_VM_READ, 4000000, &nothing, 1, remote, 1, 0));
    number("nothing remote", moved(CALL_VM_READ, 4000000, local, 1, &nothing, 1, 0));
    number("no local", moved(CALL_VM_READ, 4000000, local, 0, remote, 1, 0));
    struct span bad = { 16, 4 }, two[2] = { { (word)shared_text, 2 }, { 16, 4 } };
    struct span wide = { (word)got, 8 };
    number("bad remote", moved(CALL_VM_READ, pid, &wide, 1, &bad, 1, 0));
    number("partly remote", moved(CALL_VM_READ, pid, &wide, 1, two, 2, 0));
    number("bad local", moved(CALL_VM_READ, pid, &bad, 1, remote, 1, 0));
    struct span across = { (word)page + 4092, 8 };
    memset(got, '.', sizeof got);
    number("across", moved(CALL_VM_READ, pid, &wide, 1, &across, 1, 0));
    put(got, 8);
    put("\n", 1);
    struct span inaccessible = { (word)hidden, 4 };
    number("hidden", moved(CALL_VM_READ, pid, &wide, 1, &inaccessible, 1, 0));
    struct span data = { (word)"XY", 2 }, into = { (word)shared_text + 1, 2 }, constant = { (word)fixed_text, 2 };
    number("write", moved(CALL_VM_WRITE, pid, &data, 1, &into, 1, 0));
    number("write constant", moved(CALL_VM_WRITE, pid, &data, 1, &constant, 1, 0));
    send(go);
    waited(pid);
    number("zombie or gone", moved(CALL_VM_READ, pid, local, 1, remote, 1, 0));
    put(shared_text, 8);
    put("\n", 1);
}

// siginfo の語を、名前と答えと一緒に一行に書く。
static void words(const char *name, sword answer, const int *word_of, int count) {
    char line[512];
    word used = 0;
    while (name[used]) line[used] = name[used], used++;
    line[used++] = ' ';
    line[used++] = answer < 0 ? '-' : '+';
    word magnitude = answer < 0 ? (word)-answer : (word)answer;
    line[used++] = (char)('0' + magnitude / 10), line[used++] = (char)('0' + magnitude % 10);
    for (int i = 0; i < count; i++) {
        line[used++] = ' ';
        unsigned value = (unsigned)word_of[i];
        for (int shift = 28; shift >= 0; shift -= 4) line[used++] = "0123456789abcdef"[value >> shift & 15];
    }
    line[used++] = '\n';
    put(line, used);
}

// 番号・errno・code の後ろを、語の位置で決まる値で埋める。`filled` より後ろは 0。
static void wrote(int *told, int signo, int code, int filled) {
    told[0] = signo, told[1] = 5, told[2] = code;
    for (int i = 3; i < 32; i++) told[i] = i < filled ? 0x1010100 * i + i : 0;
}

static void told_handler(int signal, const int *told, const word *context) {
    // (送り主の利用者は、動かす利用者で替わるので書かない)
    int held[16];
    for (int i = 0; i < 16; i++) held[i] = told[i];
    if (held[2] == 0) held[sizeof(word) / 4 + 2] = 0, held[sizeof(word) / 4 + 3] = 0;
    words("handled", signal, held, 16);
    (void)context;
}

static void told_fault(int signal, const int *told, const word *context) {
    words("faulted", signal, told, 16);
#ifdef __x86_64__
    enum { FLAGS = 22, ERROR = 24, TRAP_AT = 25, ADDRESS = 27 };
#else
    enum { FLAGS = 21, ERROR = 18, TRAP_AT = 17, ADDRESS = 26 };
#endif
    number("flags", (sword)context[FLAGS]);
    number("error", (sword)context[ERROR]);
    number("trap", (sword)context[TRAP_AT]);
    number("cr2", (sword)context[ADDRESS]);
    leave(3);
}

static void listens(int signal, void (*told_to)(int, const int *, const word *)) {
    struct { void (*handler)(int, const int *, const word *); word flags; void (*restorer)(void); word mask[2]; } action = { told_to, 0x04000004, restorer, { 0, 0 } };
    call4(SYS_rt_sigaction, (word)signal, (word)&action, 0, 8);
}

// 書き換えた siginfo のうち残る欄は、番号と code で決まる。
static void rewritten_layouts(sword pid) {
    static const int signals[] = { SIGUSR1, 4, SIGTRAP, 7, 8, 11, SIGCHLD, 29, 31 };
    static const int codes[] = { 0, -1, -2, -5, -7, -8, -60, -61, 1, 2, 3, 4, 5, 6, 7, 10, 11, 12, 15, 16, 0x80, 0x81 };
    int told[32], held[32];
    for (word s = 0; s < sizeof signals / sizeof *signals; s++) {
        for (word c = 0; c < sizeof codes / sizeof *codes; c++) {
            number("signo", signals[s]);
            number("code", codes[c]);
            wrote(told, signals[s], codes[c], 32);
            sword full = ptrace(SETSIGINFO, pid, 0, (word)told);
            memset(held, 0x55, sizeof held);
            ptrace(GETSIGINFO, pid, 0, (word)held);
            words("full", full, held, 32);
            wrote(told, signals[s], codes[c], 12);
            sword small = ptrace(SETSIGINFO, pid, 0, (word)told);
            memset(held, 0x55, sizeof held);
            ptrace(GETSIGINFO, pid, 0, (word)held);
            words("small", small, held, 32);
        }
    }
}

static void rewritten(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        listens(SIGUSR1, told_handler);
        listens(SIGUSR2, told_handler);
        raise(SIGINT);
        word mask[2] = { 1u << (SIGUSR2 - 1), 0 };
        call4(SYS_rt_sigprocmask, 0, (word)mask, 0, 8);
        raise(SIGINT);
        number("blocking", 1);
        call4(SYS_rt_sigprocmask, 1, (word)mask, 0, 8);
        listens(11, told_fault);
        *(volatile int *)16 = 1;
        leave(1);
    }
    int told[32];
    resumed("to child", ptrace(CONT, pid, 0, 0), pid);
    rewritten_layouts(pid);
    // 読めるのがぎりぎりの長さだけの並び。
    char *page = (char *)map(0, 8192, 3, 0x22, (word)-1);
    call3(SYS_munmap, (word)page + 4096, 4096, 0);
    int *edge = (int *)(page + 4096 - 48);
    memset(edge, 0, 48);
    edge[0] = SIGUSR1, edge[2] = -1;
    number("edge", ptrace(SETSIGINFO, pid, 0, (word)edge));
    edge[2] = 100;
    number("edge unknown", ptrace(SETSIGINFO, pid, 0, (word)edge));
    number("bad", ptrace(SETSIGINFO, pid, 0, 16));
    number("nobody", ptrace(SETSIGINFO, 4000000, 0, (word)told));
    // 番号を変えずに注ぎ込むと書いた通り、違う番号なら追う側が送ったことになる。
    wrote(told, SIGUSR1, -1, 12);
    number("set", ptrace(SETSIGINFO, pid, 0, (word)told));
    resumed("same", ptrace(CONT, pid, 0, SIGUSR1), pid);
    // SIGUSR2 を止めている間に注ぎ込むと、列に残り、外したときにもう一度止まる。
    wrote(told, SIGUSR2, -1, 12);
    number("set", ptrace(SETSIGINFO, pid, 0, (word)told));
    ptrace(CONT, pid, 0, SIGUSR2);
    waited(pid);
    int held[32];
    memset(held, 0, sizeof held);
    ptrace(GETSIGINFO, pid, 0, (word)held);
    words("queued", 0, held, 16);
    wrote(told, SIGUSR1, -1, 12);
    number("set", ptrace(SETSIGINFO, pid, 0, (word)told));
    resumed("other", ptrace(CONT, pid, 0, SIGUSR2), pid);
    memset(held, 0, sizeof held);
    ptrace(GETSIGINFO, pid, 0, (word)held);
    number("other signo", held[0]);
    number("other code", held[2]);
    // 命令の失敗の siginfo を書き換えても、sigcontext はそのまま。
    wrote(told, 11, 1, 12);
    number("set", ptrace(SETSIGINFO, pid, 0, (word)told));
    resumed("fault", ptrace(CONT, pid, 0, 11), pid);
}

// システムコールの停止では書けても使われず、グループの停止では書けない。
static void rewritten_elsewhere(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        listens(SIGUSR1, told_handler);
        raise(SIGINT);
        leave(2);
    }
    int told[32], held[32];
    resumed("to call", ptrace(SYSCALL, pid, 0, 0), pid);
    wrote(told, SIGUSR1, -1, 12);
    number("set", ptrace(SETSIGINFO, pid, 0, (word)told));
    memset(held, 0, sizeof held);
    ptrace(GETSIGINFO, pid, 0, (word)held);
    words("held", 0, held, 16);
    resumed("to exit", ptrace(SYSCALL, pid, 0, 0), pid);
    memset(held, 0, sizeof held);
    ptrace(GETSIGINFO, pid, 0, (word)held);
    number("fresh code", held[2]);
    resumed("to signal", ptrace(CONT, pid, 0, SIGSTOP), pid);
    resumed("to group", ptrace(CONT, pid, 0, SIGSTOP), pid);
    number("group", ptrace(SETSIGINFO, pid, 0, (word)told));
    number("group bad", ptrace(SETSIGINFO, pid, 0, 16));
    // (グループの停止を経た相手は、追う側が終わると止まったままになるので、終わるまで見る)
    resumed("interrupt", ptrace(CONT, pid, 0, 0), pid);
    resumed("end", ptrace(CONT, pid, 0, 0), pid);
}

#ifdef __x86_64__
// 4 段のページ表の利用者の番地の終わりは、FS と GS の基底に置けない (5 段の Linux では置ける)。
static void edge(void) {
    sword pid = stopped_child();
    if (pid == 0) leave(0);
    struct regs plain = registers(pid), changed = plain;
    changed.fs_base = 0x7ffffffff000;
    number("fs edge", ptrace(SETREGS, pid, 0, (word)&changed));
    changed = plain;
    changed.gs_base = 0x7ffffffff000;
    number("gs edge", ptrace(SETREGS, pid, 0, (word)&changed));
    ptrace(KILL, pid, 0, 0);
    waited(pid);
}
#endif

static word mask_of(sword pid) {
    word mask[2] = { 0, 0 };
    number("get", ptrace(GETSIGMASK, pid, 8, (word)mask));
    return mask[0];
}

static void set_mask(sword pid, word bits) {
    word mask[2] = { bits, 0 };
    number("set", ptrace(SETSIGMASK, pid, 8, (word)mask));
}

static void report_mask(const char *name) {
    word mask[2] = { 0, 0 };
    call4(SYS_rt_sigprocmask, 0, 0, (word)mask, 8);
    number(name, (sword)mask[0]);
}

// 追う側は止めるシグナルの並びを読み書きできる。待ちの間だけ替えた並びは、前の並びが見える。
static void masks(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        word usr1[2] = { 1u << (SIGUSR1 - 1), 0 }, none[2] = { 0, 0 };
        catches(SIGUSR1);
        for (int round = 0; round < 2; round++) {
            call4(SYS_rt_sigprocmask, 0, (word)usr1, 0, 8);
            raise(SIGUSR1);
            number("woken", call3(CALL_SUSPEND, (word)none, 8, 0));
            report_mask("after");
        }
        raise(SIGINT);
        report_mask("replaced");
        leave(0);
    }
    number("short", ptrace(GETSIGMASK, pid, 4, 0));
    number("bad", ptrace(GETSIGMASK, pid, 8, 16));
    number("set short", ptrace(SETSIGMASK, pid, 4, 16));
    number("set bad", ptrace(SETSIGMASK, pid, 8, 16));
    number("mask", (sword)mask_of(pid));
    resumed("suspended", ptrace(CONT, pid, 0, 0), pid);
    number("mask", (sword)mask_of(pid));
    set_mask(pid, 1u << (SIGUSR2 - 1));
    number("mask", (sword)mask_of(pid));
    resumed("again", ptrace(CONT, pid, 0, SIGUSR1), pid);
    number("mask", (sword)mask_of(pid));
    resumed("interrupt", ptrace(CONT, pid, 0, SIGUSR1), pid);
    set_mask(pid, ~(word)0);
    number("mask", (sword)mask_of(pid));
    resumed("end", ptrace(CONT, pid, 0, 0), pid);
}

struct peeking { unsigned long long from; unsigned flags; int count; };
static int queue[8][32];

static void peek_queue(const char *name, sword pid, unsigned long long from, unsigned flags, int count, sword sender) {
    struct peeking asked = { from, flags, count };
    memset(queue, 0, sizeof queue);
    sword got = ptrace(PEEKSIGINFO, pid, (word)&asked, (word)queue);
    number(name, got);
    for (sword i = 0; i < got; i++) {
        number("signo", queue[i][0]);
        number("code", queue[i][2]);
        number("sender", queue[i][sizeof(word) / 4 + 2] == (int)sender);
    }
}

// 追う側は、二つの列に残るシグナルを送った順に覗ける。
static void peeked(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        word all[2] = { ~(word)0, ~(word)0 };
        call4(SYS_rt_sigprocmask, 2, (word)all, 0, 8);
        sword self = me();
        call3(CALL_TGKILL, (word)self, (word)self, 35);
        call3(CALL_TGKILL, (word)self, (word)self, SIGUSR2);
        call3(CALL_TGKILL, (word)self, (word)self, 34);
        call3(CALL_TGKILL, (word)self, (word)self, 35);
        call3(CALL_TGKILL, (word)self, (word)self, SIGUSR2);
        raise(SIGUSR1);
        raise(SIGINT);
        raise(34);
        raise(SIGUSR1);
        // (SIGSTOP は止められない)
        raise(SIGSTOP);
        leave(0);
    }
    resumed("filled", ptrace(CONT, pid, 0, 0), pid);
    peek_queue("thread", pid, 0, 0, 8, pid);
    peek_queue("process", pid, 0, 1, 8, pid);
    peek_queue("some", pid, 1, 0, 2, pid);
    peek_queue("past", pid, 100, 0, 8, pid);
    peek_queue("far", pid, ~0ull, 0, 8, pid);
    peek_queue("none", pid, 0, 0, 0, pid);
    peek_queue("flags", pid, 0, 2, 8, pid);
    peek_queue("negative", pid, 0, 0, -1, pid);
    number("bad arguments", ptrace(PEEKSIGINFO, pid, 16, (word)queue));
    struct peeking asked = { 0, 0, 8 };
    number("bad buffer", ptrace(PEEKSIGINFO, pid, (word)&asked, 16));
    char *page = (char *)map(0, 8192, 3, 0x22, (word)-1);
    call3(SYS_munmap, (word)page + 4096, 4096, 0);
    number("partly", ptrace(PEEKSIGINFO, pid, (word)&asked, (word)page + 4096 - 128));
    ptrace(KILL, pid, 0, 0);
    waited(pid);
}

int start(word *stack) {
    drop_vdso(stack);
    const char *scene = stack[0] > 1 ? (const char *)stack[2] : "";
    static const struct { const char *name; void (*run)(void); } scenes[] = {
        { "errors", errors }, { "stops", stops }, { "delivery", delivery }, { "calls", calls }, { "memory", memory }, { "steps", steps },
        { "faults", faults }, { "interrupted", interrupted }, { "waits", waits }, { "leaving", leaving }, { "gone", gone }, { "executing", executing },
        { "attaching", attaching }, { "siblings", siblings }, { "threads", threads },
        { "seizing", seizing }, { "followed", followed }, { "threaded event", threaded_event }, { "seized fork", seized_fork }, { "executed", executed }, { "inquiries", inquiries }, { "floating", floating }, { "exiting", exiting }, { "groups exiting", groups_exiting }, { "exit orphaned", exit_orphaned }, { "partial", partial }, { "peers", peers }, { "rewritten", rewritten }, { "rewritten elsewhere", rewritten_elsewhere }, { "masks", masks }, { "peeked", peeked },
#ifdef __x86_64__
        { "wide", wide }, { "edge", edge },
#endif
    };
    for (word i = 0; i < sizeof scenes / sizeof *scenes; i++) {
        if (same(scene, scenes[i].name)) scenes[i].run();
    }
    return 0;
}
