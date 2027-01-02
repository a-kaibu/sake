// Arm64 のハードウェアのブレークポイントと監視点 (NT_ARM_HW_BREAK と NT_ARM_HW_WATCH) の場面を引数の名前で一つ動かし、番地は
// 場面の関数と変数からの差で書く。
#include "linux.h"

enum { CALL_PTRACE = 117, CALL_KILL = 129, CALL_CLONE = 220, CALL_WAIT4 = 260 };
enum { TRACEME = 0, CONT = 7, SINGLESTEP = 9, DETACH = 17, GETSIGINFO = 0x4202, GETREGSET = 0x4204, SETREGSET = 0x4205 };
enum { SIGKILL = 9, SIGTRAP = 5, SIGCHLD = 17, SIGSTOP = 19 };
enum { PRSTATUS = 1, HW_BREAK = 0x402, HW_WATCH = 0x403 };
// 制御の欄: 有効、EL0、読み書きの向き、バイトの選び。
enum { ON = 1, USER = 2 << 1, LOADS = 1 << 3, STORES = 2 << 3 };
#define BYTES(mask) ((u32)(mask) << 5)

struct vector { void *base; word length; };
struct slot { u64 address; u32 control, pad; };
struct debug { u32 information, pad; struct slot slots[16]; };
struct regs { u64 x[31], sp, pc, pstate; };

static __attribute__((aligned(64))) volatile u8 space[128];

void *memcpy(void *to, const void *from, __SIZE_TYPE__ count) {
    for (__SIZE_TYPE__ i = 0; i < count; i++) ((volatile char *)to)[i] = ((const char *)from)[i];
    return to;
}
void *memset(void *to, int value, __SIZE_TYPE__ count) {
    for (__SIZE_TYPE__ i = 0; i < count; i++) ((volatile char *)to)[i] = (char)value;
    return to;
}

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
    int status = -1;
    sword got = call4(CALL_WAIT4, (word)pid, (word)&status, 0, 0);
    number("waited", got == pid);
    number("status", status);
    return status;
}

static sword traced(void (*body)(void)) {
    sword child = fork_process();
    if (child == 0) {
        ptrace(TRACEME, 0, 0, 0);
        call3(CALL_KILL, (word)me(), SIGSTOP, 0);
        body();
        leave(0);
    }
    waited(child);
    return child;
}

static void finish(sword pid) {
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(pid);
}

static sword get(sword pid, word set, void *base, word length, word *got) {
    struct vector vector = { base, length };
    sword answer = ptrace(GETREGSET, pid, set, (word)&vector);
    *got = vector.length;
    return answer;
}
static sword put_set(sword pid, word set, void *base, word length) {
    struct vector vector = { base, length };
    return ptrace(SETREGSET, pid, set, (word)&vector);
}

// 始めの `count` 個のスロットを書く。
static sword place(sword pid, word set, const struct slot *slots, int count) {
    static struct debug debug;
    memset(&debug, 0, sizeof debug);
    memcpy(debug.slots, slots, (word)count * sizeof *slots);
    return put_set(pid, set, &debug, 8 + (word)count * sizeof *slots);
}

static void shown(sword pid, word set) {
    static struct debug debug;
    word got = 0;
    memset(&debug, 0xee, sizeof debug);
    number("get", get(pid, set, &debug, sizeof debug, &got));
    number("length", (sword)got);
    hex("information", debug.information);
    hex("pad", debug.pad);
    for (int i = 0; i < 2; i++) {
        hex("address", debug.slots[i].address - (debug.slots[i].address ? (u64)space : 0));
        hex("control", debug.slots[i].control);
        hex("slot pad", debug.slots[i].pad);
    }
    hex("last control", debug.slots[15].control);
}

// 一つのスロットに書いて、答えと読み直した値を書く。
static void tried(sword pid, word set, u64 address, u32 control) {
    struct slot slot = { address, control, 0 };
    hex("try", control);
    number("set", place(pid, set, &slot, 1));
    static struct debug debug;
    word got = 0;
    get(pid, set, &debug, sizeof debug, &got);
    hex("address", debug.slots[0].address - (debug.slots[0].address ? (u64)space : 0));
    hex("control", debug.slots[0].control);
    struct slot none = { 0, 0, 0 };
    place(pid, set, &none, 1);
}

static void stopped_body(void) {}

static void registers(void) {
    sword pid = traced(stopped_body);
    shown(pid, HW_WATCH);
    shown(pid, HW_BREAK);
    static struct debug debug;
    word got = 0;
    for (word length = 0; length <= 32; length += 4) {
        number("asked", (sword)length);
        number("get", get(pid, HW_WATCH, &debug, length, &got));
        number("length", (sword)got);
    }
    number("long get", get(pid, HW_WATCH, &debug, sizeof debug + 16, &got));
    number("length", (sword)got);
    finish(pid);
}

static void watches(void) {
    sword pid = traced(stopped_body);
    u64 at = (u64)space;
    static const struct { u32 offset, control; } cases[] = {
        { 0, ON | USER | STORES | BYTES(0xff) }, { 0, ON | USER | LOADS | BYTES(0x0f) }, { 4, ON | USER | STORES | BYTES(0x0f) }, { 0, ON | USER | STORES | BYTES(0xf0) },
        { 0, ON | USER | BYTES(0xff) }, { 0, ON | USER | STORES }, { 0, ON | USER | STORES | BYTES(0x05) }, { 0, ON | STORES | BYTES(0xff) },
        { 0, ON | 1 << 1 | STORES | BYTES(0xff) }, { 0, ON | 3 << 1 | STORES | BYTES(0xff) }, { 1, ON | USER | STORES | BYTES(0x01) }, { 2, ON | USER | STORES | BYTES(0x03) },
        { 6, ON | USER | STORES | BYTES(0xff) }, { 0, USER | BYTES(0xff) }, { 0, USER | STORES }, { 1, 0 }, { 0, ON | USER | STORES | BYTES(0xff) | 3u << 24 },
        { 0, ON | USER | STORES | BYTES(0xff) | 1u << 13 }, { 0, ON | USER | STORES | BYTES(0xff) | 1u << 31 },
    };
    for (word i = 0; i < sizeof cases / sizeof *cases; i++) tried(pid, HW_WATCH, at + cases[i].offset, cases[i].control);
    tried(pid, HW_WATCH, 0xffff000000000000ull, ON | USER | STORES | BYTES(0xff));
    tried(pid, HW_WATCH, 0xffff000000000000ull, 0);
    finish(pid);
}

static void breaks(void) {
    sword pid = traced(stopped_body);
    u64 at = (u64)space;
    static const struct { u32 offset, control; } cases[] = {
        { 0, ON | USER | BYTES(0x0f) }, { 4, ON | USER | BYTES(0x0f) }, { 2, ON | USER | BYTES(0x0f) }, { 2, ON | USER | BYTES(0x0c) }, { 1, ON | USER | BYTES(0x0f) },
        { 0, ON | USER | BYTES(0x03) }, { 0, ON | USER | BYTES(0xff) }, { 0, ON | USER | STORES | BYTES(0x0f) }, { 0, ON | BYTES(0x0f) }, { 0, USER | BYTES(0x0f) }, { 1, 0 },
    };
    for (word i = 0; i < sizeof cases / sizeof *cases; i++) tried(pid, HW_BREAK, at + cases[i].offset, cases[i].control);
    struct slot slots[16];
    memset(slots, 0, sizeof slots);
    for (int i = 0; i < 16; i++) slots[i] = (struct slot){ at + (u64)i * 8, ON | USER | BYTES(0x0f), 0 };
    for (int count = 1; count <= 16; count++) number("many", place(pid, HW_BREAK, slots, count));
    // 途中の欄だけを書く長さ。
    static struct debug debug;
    number("address only", put_set(pid, HW_BREAK, &debug, 16));
    number("no slot", put_set(pid, HW_BREAK, &debug, 8));
    number("header part", put_set(pid, HW_BREAK, &debug, 4));
    number("odd", put_set(pid, HW_BREAK, &debug, 11));
    finish(pid);
}

// 監視しているメモリに触れる命令の並び。
static __attribute__((noinline)) void accesses(void) {
    __asm__ volatile(
        "str wzr, [%0]\n ldr w2, [%0]\n str xzr, [%0, #4]\n strb wzr, [%0, #16]\n ldrb w2, [%0, #16]\n stp xzr, xzr, [%0, #24]\n ldp x2, x3, [%0, #32]\n"
        " mov x4, %0\n ldxr w2, [x4]\n stxr w3, w2, [x4]\n strb wzr, [%0, #3]\n"
        : : "r"(space) : "x2", "x3", "x4", "memory");
}

// 停止の様子を書く。番地は `base` と場面の変数からの差。
static int report(sword pid, int status, word base) {
    if ((status & 0xff) != 0x7f) return 0;
    static struct { int signo, error, code, padding; u64 address; u8 rest[104]; } told;
    memset(&told, 0, sizeof told);
    number("siginfo", ptrace(GETSIGINFO, pid, 0, (word)&told));
    number("signal", told.signo);
    number("code", told.code);
    number("error", told.error);
    static struct regs regs;
    word got = 0;
    get(pid, PRSTATUS, &regs, sizeof regs, &got);
    if (told.signo == SIGTRAP && told.code > 0) number("address", (sword)(told.address - (told.address - base < 4096 ? base : (word)space)));
    // 他のシグナルの停止は、届く番地が順番の替わり方で変わる。
    if (told.signo == SIGTRAP) number("at", (sword)(regs.pc - base));
    return 1;
}

static int next(sword pid, word request, word signal, word base) {
    number("resume", ptrace(request, pid, 0, signal));
    int status = waited(pid);
    return report(pid, status, base);
}

// 当たりのたびにスロットを止めて一命令進め、置き直す。
static void through(sword pid, word set, const struct slot *slots, int count, word base) {
    for (int i = 0; i < 20; i++) {
        if (!next(pid, CONT, 0, base)) return;
        struct slot off[4];
        memcpy(off, slots, (word)count * sizeof *slots);
        for (int at = 0; at < count; at++) off[at].control &= ~(u32)ON;
        place(pid, set, off, count);
        if (!next(pid, SINGLESTEP, 0, base)) return;
        place(pid, set, slots, count);
    }
    finish(pid);
}

static void watching(void) {
    sword pid = traced(accesses);
    struct slot slots[] = {
        { (u64)&space[0], ON | USER | STORES | BYTES(0x0f), 0 },
        { (u64)&space[8], ON | USER | STORES | BYTES(0x0f), 0 },
        { (u64)&space[16], ON | USER | LOADS | BYTES(0x01), 0 },
        { (u64)&space[32], ON | USER | LOADS | STORES | BYTES(0xff), 0 },
    };
    number("set", place(pid, HW_WATCH, slots, 4));
    through(pid, HW_WATCH, slots, 4, (word)accesses);
}

// 当たりを止めずに、一命令ずつ進める。
static void stepping(void) {
    sword pid = traced(accesses);
    struct slot slot = { (u64)&space[0], ON | USER | STORES | BYTES(0x0f), 0 };
    number("set", place(pid, HW_WATCH, &slot, 1));
    for (int i = 0; i < 3; i++) next(pid, CONT, 0, (word)accesses);
    for (int i = 0; i < 3; i++) next(pid, SINGLESTEP, 0, (word)accesses);
    finish(pid);
}

static __attribute__((noinline)) void target(void) { __asm__ volatile("nop\n nop"); }
static void twice(void) {
    target();
    target();
}

static void breaking(void) {
    sword pid = traced(twice);
    struct slot slots[] = { { (u64)target, ON | USER | BYTES(0x0f), 0 }, { (u64)target + 4, ON | USER | BYTES(0x0f), 0 } };
    number("set", place(pid, HW_BREAK, slots, 2));
    next(pid, CONT, 0, (word)target);
    next(pid, CONT, 0, (word)target);
    next(pid, SINGLESTEP, 0, (word)target);
    through(pid, HW_BREAK, slots, 2, (word)target);
}

static void inheriting(void) {
    sword grandchild = fork_process();
    if (grandchild == 0) {
        space[0] = 1;
        leave(0);
    }
    int status = -1;
    call4(CALL_WAIT4, (word)grandchild, (word)&status, 0, 0);
    // 出力は追う側と順が決まらないので、終了コードで知らせる。
    leave(status != 0);
}

static void writes(void) { space[0] = 1; }

static void leaving(void) {
    struct slot slot = { (u64)&space[0], ON | USER | STORES | BYTES(0x01), 0 };
    sword pid = traced(inheriting);
    number("set", place(pid, HW_WATCH, &slot, 1));
    next(pid, CONT, 0, (word)inheriting);
    next(pid, CONT, SIGCHLD, (word)inheriting);
    pid = traced(writes);
    number("set", place(pid, HW_WATCH, &slot, 1));
    number("detach", ptrace(DETACH, pid, 0, 0));
    waited(pid);
}

int start(word *stack) {
    static const struct { const char *name; void (*run)(void); } scenes[] = { { "registers", registers }, { "watches", watches }, { "breaks", breaks }, { "watching", watching }, { "stepping", stepping }, { "breaking", breaking }, { "leaving", leaving } };
    if (stack[0] < 2) return 2;
    const char *name = ((const char **)(stack + 1))[1];
    for (word i = 0; i < sizeof scenes / sizeof *scenes; i++) {
        if (same(name, scenes[i].name)) {
            scenes[i].run();
            return 0;
        }
    }
    return 2;
}
