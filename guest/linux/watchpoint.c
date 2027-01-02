// ハードウェアのブレークポイントと監視点の場面を引数の名前で一つ動かし、番地は場面の関数と変数からの差で書く。i386 と x86-64。
#include "linux.h"

#ifdef __x86_64__
enum { CALL_FORK = 57, CALL_EXECVE = 59, CALL_PTRACE = 101, CALL_KILL = 62, CALL_WAIT4 = 61 };
enum { DEBUG = 848, POINTER = 128, FLAGS = 144, COUNT = 88 };
#define CX "%%rcx"
#else
enum { CALL_FORK = 2, CALL_EXECVE = 11, CALL_PTRACE = 26, CALL_KILL = 37, CALL_WAIT4 = 114 };
enum { DEBUG = 252, POINTER = 48, FLAGS = 56, COUNT = 4 };
#define CX "%%ecx"
#endif
enum { TRACEME = 0, PEEKUSER = 3, POKEUSER = 6, CONT = 7, SINGLESTEP = 9, DETACH = 17, GETSIGINFO = 0x4202 };
enum { SIGKILL = 9, SIGTRAP = 5, SIGCHLD = 17, SIGSTOP = 19 };
enum { EXECUTE = 0, WRITES = 1, ACCESSES = 3 };
enum { ONE = 0, TWO = 1, EIGHT = 2, FOUR = 3 };

static __attribute__((aligned(64))) volatile u8 space[128];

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
static void raise(int signal) { call3(CALL_KILL, (word)me(), (word)signal, 0); }

static int waited(sword pid) {
    int status = -1;
    sword got = call4(CALL_WAIT4, (word)pid, (word)&status, 0, 0);
    number("waited", got == pid);
    number("status", status);
    return status;
}

static word user(sword pid, word offset) {
    word value = 0;
    sword answer = ptrace(PEEKUSER, pid, offset, (word)&value);
    if (answer) number("peek failed", answer);
    return value;
}
static word debug(sword pid, int index) { return user(pid, DEBUG + (word)index * sizeof(word)); }
static sword place(sword pid, int index, word value) { return ptrace(POKEUSER, pid, DEBUG + (word)index * sizeof(word), value); }
// DR7 のスロット `index` を有効にする欄。
static word enabled(int index, int kind, int size) { return (1ul << (index * 2)) | ((word)(kind | size << 2) << (16 + index * 4)); }

// 追われる子を作って、始めの停止を待つ。
static sword traced(void (*body)(void)) {
    sword child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        ptrace(TRACEME, 0, 0, 0);
        raise(SIGSTOP);
        body();
        leave(0);
    }
    waited(child);
    return child;
}

// 停止の様子を書く。番地は `base` からの差。終わっていれば 0 を返す。
static int report(sword pid, int status, word base) {
    if ((status & 0xff) != 0x7f) return 0;
    // si_addr は番地の幅に揃う (x86-64 は 16 バイト目、i386 は 12 バイト目)。
    struct { int signo, error, code; word address; } told;
    static union { u8 bytes[128]; } whole;
    for (word i = 0; i < sizeof whole.bytes; i++) whole.bytes[i] = 0;
    number("siginfo", ptrace(GETSIGINFO, pid, 0, (word)&whole));
    __builtin_memcpy(&told, &whole, sizeof told);
    number("signal", told.signo);
    number("code", told.code);
    // execve の後の停止などカーネルの例外でない停止は、番地の欄が番号なので書かない。
    if (told.signo == SIGTRAP && told.code > 0) number("address", (sword)(told.address - user(pid, POINTER)));
    // 他のシグナルの停止は、届く番地が順番の替わり方で変わる。
    if (told.signo == SIGTRAP) number("at", (sword)(user(pid, POINTER) - base));
    number("dr6", (sword)(debug(pid, 6) & 0xffffff));
    number("resume flag", (user(pid, FLAGS) >> 16) & 1);
    return 1;
}

// `request` で再開して次の停止を書く。
static int next(sword pid, word request, word signal, word base) {
    number("resume", ptrace(request, pid, 0, signal));
    int status = waited(pid);
    return report(pid, status, base);
}

// 終わるまで続ける。
static void through(sword pid, word base) {
    for (int i = 0; i < 20 && next(pid, CONT, 0, base); i++) {}
}
static void finish(sword pid) {
    call3(CALL_KILL, (word)pid, SIGKILL, 0);
    waited(pid);
}

static void stopped_body(void) {}

static void registers(void) {
    sword pid = traced(stopped_body);
    for (int i = 0; i < 8; i++) number("initial", (sword)debug(pid, i));
    static const word values[] = { 0x1001, 0x10001, 0x20001, 0x30001, 0x40001, 0x80001, 0x90001, 0x50001, 0xd0001, 0xf0001, 0x20000, 0xf, 0x10, 0x1ff, 0x100, 0x2000, 0x300000 };
    number("address", place(pid, 0, (word)space));
    for (word i = 0; i < sizeof values / sizeof *values; i++) {
        number("control", place(pid, 7, values[i]));
        number("reads", (sword)debug(pid, 7));
        place(pid, 7, 0);
    }
    // 揃わない番地は、無効なら置けて、長さのあるスロットを有効にできない。
    number("odd", place(pid, 0, (word)space + 1));
    number("two", place(pid, 7, enabled(0, WRITES, TWO)));
    number("one", place(pid, 7, enabled(0, WRITES, ONE)));
    place(pid, 7, 0);
    place(pid, 0, (word)space);
    number("four", place(pid, 7, enabled(0, WRITES, FOUR)));
    number("moved", place(pid, 0, (word)space + 2));
    number("reads", (sword)(debug(pid, 0) - (word)space));
    // 一つでも置けないスロットがあれば、何も変わらない。
    place(pid, 1, (word)space + 1);
    number("both", place(pid, 7, enabled(0, WRITES, FOUR) | enabled(1, WRITES, TWO)));
    number("kept", debug(pid, 7) == enabled(0, WRITES, FOUR));
    number("high", place(pid, 2, (word)-4096));
    number("four", place(pid, 4, 1));
    number("five", place(pid, 5, 1));
    number("four reads", (sword)debug(pid, 4));
    number("status", place(pid, 6, 0x1234));
    number("reads", (sword)debug(pid, 6));
    finish(pid);
}

static __attribute__((noinline)) void target(void) { __asm__ volatile("nop\n nop"); }
static void twice(void) {
    target();
    target();
}

static void execute(void) {
    sword pid = traced(twice);
    word base = (word)target;
    place(pid, 0, base);
    number("enable", place(pid, 7, enabled(0, EXECUTE, ONE)));
    next(pid, CONT, 0, base);
    // RF を落とすと、同じ命令でもう一度止まる。
    word value = user(pid, FLAGS) & ~0x10000ul;
    number("clear", ptrace(POKEUSER, pid, FLAGS, value));
    next(pid, CONT, 0, base);
    next(pid, SINGLESTEP, 0, base);
    through(pid, base);
}

static __attribute__((noinline)) void accesses(void);
static void accesses(void) {
    u32 value;
    __asm__ volatile("movl %1, %0" : "=r"(value) : "m"(*(volatile u32 *)&space[0]));
    __asm__ volatile("movl $5, %0" : "=m"(*(volatile u32 *)&space[0]));
    __asm__ volatile("movb $1, %0" : "=m"(*(volatile u8 *)&space[4]));
    __asm__ volatile("movl $1, %0" : "=m"(*(volatile u32 *)&space[6]));
    __asm__ volatile("movl $1, %0" : "=m"(*(volatile u32 *)&space[9]));
    __asm__ volatile("movl %1, %0" : "=r"(value) : "m"(*(volatile u32 *)&space[16]));
    __asm__ volatile("lock addl $1, %0" : "+m"(*(volatile u32 *)&space[16]));
    // 監視している所から所へ写す一命令。
    volatile u8 *from = &space[0], *to = &space[16];
    __asm__ volatile("movsb" : "+S"(from), "+D"(to) : : "memory");
    // カーネルの書き込みでは止まらない。
    sword file = call3(SYS_openat, (word)-100, (word)"/dev/zero", 0);
    call3(SYS_read, (word)file, (word)&space[0], 8);
    call3(SYS_close, (word)file, 0, 0);
    __asm__ volatile("movl $7, %0" : "=m"(*(volatile u32 *)&space[32]));
}

static void watch(void) {
    sword pid = traced(accesses);
    word base = (word)accesses;
    place(pid, 0, (word)&space[0]);
    place(pid, 1, (word)&space[8]);
    place(pid, 2, (word)&space[16]);
    number("enable", place(pid, 7, enabled(0, WRITES, FOUR) | enabled(1, WRITES, TWO) | enabled(2, ACCESSES, FOUR) | enabled(3, WRITES, ONE)));
    through(pid, base);
}

static __attribute__((noinline)) void repeated(void);
static void repeated(void) {
    volatile u8 *to = &space[0];
    word count = 32;
    __asm__ volatile("rep stosb" : "+D"(to), "+c"(count) : "a"(7) : "memory");
    volatile u8 *from = &space[0];
    to = &space[64];
    count = 8;
    __asm__ volatile("rep movsb" : "+S"(from), "+D"(to), "+c"(count) : : "memory");
}

static void repeat(void) {
    sword pid = traced(repeated);
    word base = (word)repeated;
    place(pid, 0, (word)&space[10]);
    place(pid, 1, (word)&space[67]);
    number("enable", place(pid, 7, enabled(0, WRITES, ONE) | enabled(1, WRITES, ONE)));
    for (int i = 0; i < 4 && next(pid, CONT, 0, base); i++) number("left", (sword)user(pid, COUNT));
}

static __attribute__((noinline)) void steps(void);
static void steps(void) {
    raise(SIGSTOP);
    __asm__ volatile("movl $1, %0" : "=m"(*(volatile u32 *)&space[0]));
    __asm__ volatile("nop");
    __asm__ volatile("int3");
}

static void stepping(void) {
    sword pid = traced(steps);
    word base = (word)steps;
    // 監視点が無くても、一命令ごとの停止は DR6 の BS を立てる。
    next(pid, SINGLESTEP, 0, base);
    place(pid, 0, (word)&space[0]);
    number("enable", place(pid, 7, enabled(0, WRITES, FOUR)));
    next(pid, CONT, 0, base);
    // 自分への SIGSTOP の停止まで進めてから、監視している書き込みを一命令ずつ越える。
    for (int i = 0; i < 200 && next(pid, SINGLESTEP, 0, base); i++) {
        if (debug(pid, 6) & 1) break;
    }
    next(pid, SINGLESTEP, 0, base);
    next(pid, CONT, 0, base);
    finish(pid);
}

static void inheriting(void) {
    sword grandchild = call3(CALL_FORK, 0, 0, 0);
    if (grandchild == 0) {
        space[0] = 1;
        leave(0);
    }
    int status = -1;
    call4(CALL_WAIT4, (word)grandchild, (word)&status, 0, 0);
    // 出力は追う側と順が決まらないので、終了コードで知らせる。
    space[0] = 2;
    leave(status != 0);
}

static void inherited(void) {
    sword pid = traced(inheriting);
    place(pid, 0, (word)&space[0]);
    number("enable", place(pid, 7, enabled(0, WRITES, ONE)));
    word base = (word)inheriting;
    // 孫の終わりのシグナルは届ける。
    next(pid, CONT, 0, base);
    next(pid, CONT, SIGCHLD, base);
    through(pid, base);
}

static const char *self;
static void executing(void) {
    const char *arguments[] = { self, "executed", 0 };
    call3(CALL_EXECVE, (word)self, (word)arguments, 0);
}

static void execution(void) {
    sword pid = traced(executing);
    place(pid, 0, (word)&space[0]);
    number("enable", place(pid, 7, enabled(0, WRITES, ONE)));
    next(pid, CONT, 0, (word)executing);
    number("dr0", (sword)debug(pid, 0));
    number("dr7", (sword)debug(pid, 7));
    through(pid, (word)executing);
}

static void writes(void) { space[0] = 1; }

static void detached(void) {
    sword pid = traced(writes);
    place(pid, 0, (word)&space[0]);
    number("enable", place(pid, 7, enabled(0, WRITES, ONE)));
    number("detach", ptrace(DETACH, pid, 0, 0));
    waited(pid);
}

static int scene(const char *name) {
    static const struct { const char *name; void (*run)(void); } scenes[] = { { "registers", registers }, { "execute", execute }, { "watch", watch }, { "repeat", repeat }, { "stepping", stepping }, { "inherited", inherited }, { "execution", execution }, { "detached", detached } };
    for (word i = 0; i < sizeof scenes / sizeof *scenes; i++) {
        if (same(name, scenes[i].name)) {
            scenes[i].run();
            return 0;
        }
    }
    if (same(name, "executed")) {
        space[0] = 1;
        return 0;
    }
    return 2;
}

int start(word *stack) {
    word count = stack[0];
    const char **arguments = (const char **)(stack + 1);
    if (count < 2) return 2;
    self = arguments[0];
    return scene(arguments[1]);
}
