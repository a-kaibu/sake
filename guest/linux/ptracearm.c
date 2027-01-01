// Arm64 の ptrace の場面を引数の名前で一つ動かし、番号と番地に依らない事実を書く。順は wait4 とパイプで決める。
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

enum { CALL_PTRACE = 117, CALL_KILL = 129, CALL_PIPE2 = 59, CALL_CLONE = 220, CALL_WAIT4 = 260, CALL_NANOSLEEP = 101 };
enum { TRACEME = 0, PEEKDATA = 2, PEEKUSER = 3, POKEUSER = 6, CONT = 7, SINGLESTEP = 9, GETREGS = 12, SETREGS = 13, GETFPREGS = 14, SETFPREGS = 15, GETFPXREGS = 18, SYSCALL = 24, SETOPTIONS = 0x4200, GETEVENTMSG = 0x4201, GETSIGINFO = 0x4202, GETREGSET = 0x4204, SETREGSET = 0x4205, SYSCALL_INFO = 0x420e };
enum { SIGTRAP = 5, SIGUSR1 = 10, SIGUSR2 = 12, SIGCHLD = 17, SIGSTOP = 19 };
enum { TRACESYSGOOD = 1, TRACEFORK = 2, TRACEEXEC = 0x10, TRACEEXIT = 0x40 };
enum { PRSTATUS = 1, FPREG = 2, TLS = 0x401, HW_BREAK = 0x402, SYSTEM_CALL = 0x404 };

struct regs { word x[31], sp, pc, pstate; };
struct information { int signo, error, code, padding; word first; int fields[26]; };
struct vector { void *base; word length; };
struct fpsimd { u64 v[64]; u32 fpsr, fpcr, reserved[2]; };
struct about { u8 op, pad[3]; u32 arch; u64 ip, sp; union { struct { u64 nr, args[6]; } entry; struct { long long rval; u8 error; } exit; } u; };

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
static sword fork_process(void) { return call6(CALL_CLONE, SIGCHLD, 0, 0, 0, 0, 0); }

static int waited(sword pid) {
    int status = 0;
    sword got = call4(CALL_WAIT4, (word)pid, (word)&status, 0, 0);
    number("waited", got == pid);
    number("status", status);
    return status;
}

static sword stopped_child(void) {
    sword pid = fork_process();
    if (pid == 0) {
        ptrace(TRACEME, 0, 0, 0);
        call3(CALL_KILL, (word)me(), SIGSTOP, 0);
    } else {
        waited(pid);
    }
    return pid;
}

static sword regset(word request, sword pid, word set, void *data, word *length) {
    struct vector vector = { data, *length };
    sword result = ptrace(request, pid, set, (word)&vector);
    *length = vector.length;
    return result;
}

static struct regs registers(sword pid) {
    struct regs regs = { 0 };
    word length = sizeof regs;
    regset(GETREGSET, pid, PRSTATUS, &regs, &length);
    return regs;
}

static void set_registers(sword pid, struct regs *regs) {
    word length = sizeof *regs;
    number("set", regset(SETREGSET, pid, PRSTATUS, regs, &length));
}

static int called(sword pid) {
    int call = 0;
    word length = sizeof call;
    regset(GETREGSET, pid, SYSTEM_CALL, &call, &length);
    return call;
}

static void about(sword pid) {
    struct about about = { 0 };
    number("about", ptrace(SYSCALL_INFO, pid, sizeof about, (word)&about));
    number("op", about.op);
    number("arch", about.arch == 0xC00000B7);
    if (about.op == 1) {
        number("nr", (sword)about.u.entry.nr);
        number("arg0", (sword)about.u.entry.args[0]);
        // (write の二つ目の引数は番地)
        if (about.u.entry.nr != SYS_write) number("arg1", (sword)about.u.entry.args[1]);
    }
    if (about.op == 2) {
        number("rval", about.u.exit.rval);
        number("error", about.u.exit.error);
    }
}

// 停止の所のレジスタのうち、番地でない所。`x0` が番地になりうる所は書かない。
static void show(sword pid) {
    struct regs regs = registers(pid);
    number("x0", (sword)regs.x[0]);
    number("x7", (sword)regs.x[7]);
    number("x8", (sword)regs.x[8]);
    number("syscallno", called(pid));
    about(pid);
}

static void signal_shown(sword pid) {
    struct information info = { 0 };
    number("information", ptrace(GETSIGINFO, pid, 0, (word)&info));
    number("signo", info.signo);
    number("code", info.code);
}

static void go(word request, sword pid, word signal) {
    ptrace(request, pid, 0, signal);
    waited(pid);
}

// x7 に目印を置いて呼び出し、戻った後の x7 を `after` に書く。
static sword marked(word call, word a, word b, word *after) {
    register word x8 __asm__("x8") = call;
    register word x0 __asm__("x0") = a;
    register word x1 __asm__("x1") = b;
    register word x7 __asm__("x7") = 0x77;
    __asm__ volatile("svc #0" : "+r"(x0), "+r"(x7) : "r"(x8), "r"(x1) : "memory", "cc");
    *after = x7;
    return (sword)x0;
}

static void calls(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        word after = 0;
        number("close", marked(SYS_close, 1000, 5, &after));
        number("x7 after", (sword)after);
        number("unknown", marked(1000, 12, 0, &after));
        number("minus", marked((word)-1, 34, 0, &after));
        leave(3);
    }
    ptrace(SETOPTIONS, pid, 0, TRACESYSGOOD);
    for (int i = 0; i < 24; i++) {
        ptrace(SYSCALL, pid, 0, 0);
        if ((waited(pid) & 0x7F) != 0x7F) return;
        show(pid);
        signal_shown(pid);
    }
}

static void rewritten(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        word after = 0;
        number("changed argument", marked(SYS_close, 1000, 0, &after));
        number("skipped", marked(SYS_close, 1000, 0, &after));
        number("skipped silently", marked(SYS_close, 1001, 0, &after));
        // (利用者の番号は機械で違う)
        number("other is a user", marked(SYS_close, 1002, 0, &after) < 100000);
        number("x8 ignored", marked(SYS_close, 1003, 0, &after));
        number("x7", (sword)after);
        leave(4);
    }
    ptrace(SETOPTIONS, pid, 0, TRACESYSGOOD);
    go(SYSCALL, pid, 0); // 最初の close の入り
    struct regs regs = registers(pid);
    regs.x[0] = (word)-1;
    regs.x[7] = 0x1234;
    set_registers(pid, &regs);
    show(pid);
    go(SYSCALL, pid, 0);
    show(pid);
    for (;;) {
        go(SYSCALL, pid, 0);
        if (called(pid) == SYS_close) break;
    }
    // 番号を -1 にすると呼ばず、答えは置いた x0。
    int skip = -1;
    word length = sizeof skip;
    regs = registers(pid);
    regs.x[0] = 55;
    set_registers(pid, &regs);
    number("set call", regset(SETREGSET, pid, SYSTEM_CALL, &skip, &length));
    show(pid);
    go(SYSCALL, pid, 0);
    show(pid);
    for (;;) {
        go(SYSCALL, pid, 0);
        if (called(pid) == SYS_close) break;
    }
    // x0 を置かないと、答えは最初の引数。
    length = sizeof skip;
    regset(SETREGSET, pid, SYSTEM_CALL, &skip, &length);
    go(SYSCALL, pid, 0);
    show(pid);
    for (;;) {
        go(SYSCALL, pid, 0);
        if (called(pid) == SYS_close) break;
    }
    // 番号を替えると、その呼び出しになる。
    int other = SYS_getuid32;
    length = sizeof other;
    regset(SETREGSET, pid, SYSTEM_CALL, &other, &length);
    go(SYSCALL, pid, 0);
    number("is user", registers(pid).x[0] < 100000);
    for (;;) {
        go(SYSCALL, pid, 0);
        if (called(pid) == SYS_close) break;
    }
    // x8 を替えても、呼び出しは替わらない。
    regs = registers(pid);
    regs.x[8] = SYS_getuid32;
    set_registers(pid, &regs);
    go(SYSCALL, pid, 0);
    show(pid);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

static void requests(void) {
    sword pid = stopped_child();
    if (pid == 0) leave(5);
    word value = 0;
    number("peek user", ptrace(PEEKUSER, pid, 0, (word)&value));
    number("poke user", ptrace(POKEUSER, pid, 0, 0));
    u8 room[600];
    number("get regs", ptrace(GETREGS, pid, 0, (word)room));
    number("set regs", ptrace(SETREGS, pid, 0, (word)room));
    number("get fp", ptrace(GETFPREGS, pid, 0, (word)room));
    number("set fp", ptrace(SETFPREGS, pid, 0, (word)room));
    number("get fpx", ptrace(GETFPXREGS, pid, 0, (word)room));
    static const struct { word set, length; } wanted[] = {
        { PRSTATUS, 600 }, { PRSTATUS, 8 }, { PRSTATUS, 12 }, { FPREG, 600 }, { FPREG, 4 }, { FPREG, 2 },
        { TLS, 600 }, { TLS, 8 }, { TLS, 4 }, { SYSTEM_CALL, 600 }, { SYSTEM_CALL, 2 }, { 0x200, 8 }, { 0x202, 8 }, { 99, 8 },
    };
    for (word i = 0; i < sizeof wanted / sizeof *wanted; i++) {
        word length = wanted[i].length;
        number("set", (sword)wanted[i].set);
        number("asked", (sword)wanted[i].length);
        number("get", regset(GETREGSET, pid, wanted[i].set, room, &length));
        number("got", (sword)length);
    }
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

static void writes(void) {
    sword pid = stopped_child();
    if (pid == 0) {
        register word x19 __asm__("x19") = 1;
        register word x0 __asm__("x0") = (word)me();
        register word x1 __asm__("x1") = SIGSTOP;
        register word x8 __asm__("x8") = CALL_KILL;
        word tls = 0;
        u64 v0 = 0, v1 = 0;
        __asm__ volatile("msr tpidr_el0, %0" :: "r"((word)0x1111));
        __asm__ volatile("fmov d0, %0\n fmov d1, %0" :: "r"((word)0x22) : "v0", "v1");
        // 二度目の停止で、追う側が書き換える。
        __asm__ volatile("svc #0\n mrs %0, tpidr_el0\n fmov %1, d0\n fmov %2, d1" : "=r"(tls), "=r"(v0), "=r"(v1), "+r"(x19), "+r"(x0) : "r"(x1), "r"(x8) : "memory");
        number("x19", (sword)x19);
        number("tls", (sword)tls);
        number("v0", (sword)v0);
        number("v1", (sword)v1);
        leave(6);
    }
    go(CONT, pid, 0);
    struct regs regs = registers(pid);
    struct regs bad = regs;
    bad.pstate |= 5; // EL1h
    set_registers(pid, &bad);
    bad.pstate = regs.pstate | 0x80; // 割り込みの遮り
    set_registers(pid, &bad);
    number("unchanged", registers(pid).pstate == regs.pstate);
    regs.pstate = (regs.pstate & ~(word)0xF0000000) | 0xA0000000 | 0x2000;
    regs.x[19] = 4321;
    set_registers(pid, &regs);
    number("conditions", (sword)(registers(pid).pstate & 0xF0000000));
    number("reserved dropped", (registers(pid).pstate & 0x2000) == 0);
    struct { word tpidr, second; } tls = { 0, 0 };
    word length = sizeof tls;
    number("get tls", regset(GETREGSET, pid, TLS, &tls, &length));
    number("tls", (sword)tls.tpidr);
    number("second", (sword)tls.second);
    tls.tpidr = 0x3333, tls.second = 0x44;
    length = sizeof tls;
    number("set tls", regset(SETREGSET, pid, TLS, &tls, &length));
    tls.tpidr = tls.second = 9;
    length = sizeof tls;
    regset(GETREGSET, pid, TLS, &tls, &length);
    number("tls", (sword)tls.tpidr);
    number("second", (sword)tls.second);
    struct fpsimd fp = { 0 };
    length = sizeof fp;
    number("get fp", regset(GETREGSET, pid, FPREG, &fp, &length));
    number("length", (sword)length);
    number("d0", (sword)fp.v[0]);
    number("d1", (sword)fp.v[2]);
    // 先頭の 16 バイトだけを替える。
    fp.v[0] = 0x55;
    length = 16;
    number("set fp", regset(SETREGSET, pid, FPREG, &fp, &length));
    number("length", (sword)length);
    length = sizeof fp;
    regset(GETREGSET, pid, FPREG, &fp, &length);
    number("d0", (sword)fp.v[0]);
    number("d1", (sword)fp.v[2]);
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

static void stepped(void) {
    sword pid = fork_process();
    if (pid == 0) {
        ptrace(TRACEME, 0, 0, 0);
        register word x0 __asm__("x0") = (word)me();
        register word x1 __asm__("x1") = SIGSTOP;
        register word x8 __asm__("x8") = CALL_KILL;
        register word x9 __asm__("x9") = 0;
        __asm__ volatile("svc #0\n mov x9, #1\n add x9, x9, #2\n mov x8, #172\n svc #0\n add x9, x9, #1\n add x9, x9, #1" : "+r"(x0), "+r"(x8), "+r"(x9) : "r"(x1) : "memory", "cc");
        leave((int)x9);
    }
    waited(pid);
    word start = registers(pid).pc;
    for (int i = 0; i < 6; i++) {
        go(SINGLESTEP, pid, 0);
        signal_shown(pid);
        struct regs regs = registers(pid);
        number("pc", (sword)(regs.pc - start));
        number("x9", (sword)regs.x[9]);
        number("x8", (sword)regs.x[8]);
        number("syscallno", called(pid));
    }
    ptrace(CONT, pid, 0, 0);
    waited(pid);
}

static volatile int caught;
static void handler(int signal) { caught += signal; }

static void interrupted(void) {
    int link[2];
    call3(CALL_PIPE2, (word)link, 0, 0);
    sword pid = stopped_child();
    if (pid == 0) {
        struct { word handler, flags, restorer, mask; } action = { (word)handler, 0, 0, 0 };
        call4(SYS_rt_sigaction, SIGUSR2, (word)&action, 0, 8);
        char byte = 0;
        number("read", call3(SYS_read, (word)link[0], (word)&byte, 1));
        number("byte", byte);
        struct { sword seconds, nanoseconds; } span = { 0, 30000000 };
        number("slept", call3(CALL_NANOSLEEP, (word)&span, 0, 0));
        number("read again", call3(SYS_read, (word)link[0], (word)&byte, 1));
        number("caught", caught);
        leave(2);
    }
    ptrace(SETOPTIONS, pid, 0, TRACESYSGOOD);
    // 呼び出し `call` の入りまで進み、`signal` を残して、出とシグナルの停止を見る。
    static const struct { word call, signal, deliver; } rounds[] = {
        { SYS_read, SIGUSR1, 0 }, { CALL_NANOSLEEP, SIGUSR1, 0 }, { SYS_read, SIGUSR2, SIGUSR2 },
    };
    for (int round = 0; round < 3; round++) {
        for (;;) {
            go(SYSCALL, pid, 0);
            if (registers(pid).x[7] == 0 && called(pid) == (int)rounds[round].call) break;
        }
        word entry = registers(pid).pc;
        call3(CALL_KILL, (word)pid, rounds[round].signal, 0);
        go(SYSCALL, pid, 0);
        number("exit x0", (sword)registers(pid).x[0]);
        number("pc", (sword)(registers(pid).pc - entry));
        go(SYSCALL, pid, 0);
        number("signal x0 below 16", registers(pid).x[0] < 16);
        number("pc", (sword)(registers(pid).pc - entry));
        number("syscallno", called(pid));
        signal_shown(pid);
        if (rounds[round].signal == SIGUSR1) {
            // 止めたシグナルは配らず、呼び出しをやり直す。
            go(SYSCALL, pid, rounds[round].deliver);
            number("x7", (sword)registers(pid).x[7]);
            number("x8", (sword)registers(pid).x[8]);
            number("syscallno", called(pid));
            if (round == 0) call3(SYS_write, (word)link[1], (word)"q", 1);
            go(SYSCALL, pid, 0);
            number("done x0", (sword)registers(pid).x[0]);
        } else {
            ptrace(CONT, pid, 0, rounds[round].deliver);
            waited(pid);
        }
    }
}

static void events(word *stack) {
    sword pid = stopped_child();
    if (pid == 0) {
        sword child = fork_process();
        if (child == 0) leave(8);
        int status = 0;
        call4(CALL_WAIT4, (word)child, (word)&status, 0, 0);
        number("child status", status);
        static char done[] = "done";
        char *arguments[] = { (char *)stack[1], done, 0 };
        call3(SYS_execve, stack[1], (word)arguments, 0);
        leave(9);
    }
    ptrace(SETOPTIONS, pid, 0, TRACESYSGOOD | TRACEFORK | TRACEEXEC | TRACEEXIT);
    go(CONT, pid, 0);
    word born = 0;
    ptrace(GETEVENTMSG, pid, 0, (word)&born);
    number("x0 is flags", registers(pid).x[0] == SIGCHLD);
    number("x7", (sword)registers(pid).x[7]);
    number("syscallno", called(pid));
    signal_shown(pid);
    about(pid);
    waited((sword)born);
    number("born x0", (sword)registers((sword)born).x[0]);
    number("born syscallno", called((sword)born));
    ptrace(CONT, (sword)born, 0, 0);
    waited((sword)born);
    number("born exit x0", (sword)registers((sword)born).x[0]);
    number("born syscallno", called((sword)born));
    ptrace(CONT, (sword)born, 0, 0);
    waited((sword)born);
    go(CONT, pid, 0);
    signal_shown(pid);
    ptrace(CONT, pid, 0, 0);
    for (;;) {
        int status = waited(pid);
        if ((status & 0x7F) != 0x7F) return;
        number("x0", (sword)registers(pid).x[0]);
        number("x1", (sword)registers(pid).x[1]);
        number("x7", (sword)registers(pid).x[7]);
        number("x8", (sword)registers(pid).x[8]);
        number("syscallno", called(pid));
        signal_shown(pid);
        ptrace(CONT, pid, 0, 0);
    }
}

int start(word *stack) {
    const char *scene = stack[0] > 1 ? (const char *)stack[2] : "";
    if (same(scene, "done")) return 7;
    if (same(scene, "calls")) calls();
    else if (same(scene, "rewritten")) rewritten();
    else if (same(scene, "requests")) requests();
    else if (same(scene, "writes")) writes();
    else if (same(scene, "stepped")) stepped();
    else if (same(scene, "interrupted")) interrupted();
    else if (same(scene, "events")) events(stack);
    else return 100;
    return 0;
}
