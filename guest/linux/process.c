// fork・wait4・execve の場面を引数の名前で一つ動かし、番号に依らない事実を書く。書く順は wait4 で決める。
#include "linux.h"

#ifdef __aarch64__
enum { CALL_CLONE = 220, CALL_WAIT4 = 260, CALL_EXECVE = 221, CALL_GETPID = 172, CALL_GETPPID = 173, CALL_PIPE = 59, CALL_FCNTL = 25, CALL_CLOSE = 57, CALL_BRK = 214, CALL_UMASK = 166 };
#else
enum { CALL_FORK = 2, CALL_CLONE = 120, CALL_WAIT4 = 114, CALL_WAITPID = 7, CALL_EXECVE = 11, CALL_GETPID = 20, CALL_GETPPID = 64, CALL_PIPE = 42, CALL_FCNTL = 55, CALL_CLOSE = 6, CALL_BRK = 45, CALL_UMASK = 60 };
#endif

enum { SIGCHLD = 17, CHILD_CLEARTID = 0x200000, CHILD_SETTID = 0x1000000, PARENT_SETTID = 0x100000, WNOHANG = 1, PAGE = 4096 };

static sword fork_process(void) { return call5(CALL_CLONE, SIGCHLD, 0, 0, 0, 0); }
static sword wait_for(sword pid, int *status, int options) { return call4(CALL_WAIT4, (word)pid, (word)status, (word)options, 0); }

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

// 子を一つ待ち、番号が合うかと終わり方を書く。
static void reap(sword pid) {
    int status = -1;
    sword got = wait_for(pid, &status, 0);
    number("waited", got == pid || (pid == -1 && got > 0));
    number("status", status);
}

static void basic(void) {
    sword parent = call3(CALL_GETPID, 0, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        number("child parent", call3(CALL_GETPPID, 0, 0, 0) == parent);
        number("child own", call3(CALL_GETPID, 0, 0, 0) != parent);
        leave(7);
    }
    reap(-1);
    number("again", wait_for(-1, 0, 0));
    number("nohang", wait_for(-1, 0, WNOHANG));
    number("other", wait_for(pid + 100, 0, 0));
}

static int value = 1;

static void memory(void) {
    char *end = (char *)call3(CALL_BRK, 0, 0, 0);
    call3(CALL_BRK, (word)(end + 2 * PAGE), 0, 0);
    end[0] = 2;
    volatile int *own = (int *)map(0, PAGE, 3, 0x22, (word)-1);
    volatile char *shared = (char *)map(0, 4 * PAGE, 3, 0x21, (word)-1);
    *own = 3;
    shared[0] = 4;
    int stack = 5;
    sword pid = fork_process();
    if (pid == 0) {
        number("child sees", value + end[0] + *own + shared[0] + stack);
        value = 10, end[0] = 20, *own = 30, stack = 50;
        shared[0] = 40;
        shared[3 * PAGE] = 41;
        end[PAGE] = 21;
        __asm__ volatile("" : "+m"(stack));
        leave(0);
    }
    reap(pid);
    __asm__ volatile("" : "+m"(stack));
    number("data", value);
    number("heap", end[0] + end[PAGE]);
    number("mapped", *own);
    number("stack", stack);
    number("shared", shared[0]);
    number("shared later", shared[3 * PAGE]);
}

// 開いたもの (内容と旗) は親子で分け合い、記述子を閉じることと umask の変更は子だけのもの (居る所の分け方は sake-files の試験が確かめる)。
static void files(void) {
    int ends[2] = {-1, -1};
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        number("child wrote", call3(SYS_write, (word)ends[1], (word)"abcd", 4));
        call3(CALL_FCNTL, (word)ends[0], 4, 0x800);
        call3(CALL_UMASK, 0777, 0, 0);
        call3(CALL_CLOSE, (word)ends[0], 0, 0);
        leave(0);
    }
    reap(pid);
    number("nonblock", (call3(CALL_FCNTL, (word)ends[0], 3, 0) & 0x800) != 0);
    number("mask", call3(CALL_UMASK, 022, 0, 0));
    char back[4];
    number("read", call3(SYS_read, (word)ends[0], (word)back, 4));
    put(back, 4);
    text("\n");
}

static void tree(void) {
    sword pids[3];
    for (int i = 0; i < 3; i++) {
        pids[i] = fork_process();
        if (pids[i] == 0) {
            sword inner = fork_process();
            if (inner == 0) leave(i + 1);
            int status = 0;
            wait_for(inner, &status, 0);
            leave((status >> 8) * 10);
        }
    }
    for (int i = 2; i >= 0; i--) reap(pids[i]);
    number("none", wait_for(-1, 0, 0));
}

static void many(void) {
    sword sum = 0;
    for (int i = 0; i < 40; i++) {
        sword pid = fork_process();
        if (pid == 0) leave(i);
        int status = 0;
        wait_for(pid, &status, 0);
        sum += status >> 8;
    }
    number("sum", sum);
}

// 子は長く回ってから終わる。親は待たない読み方を繰り返すので、順番が回らなければ終わらない。
static void spin(void) {
    sword pid = fork_process();
    if (pid == 0) {
        for (volatile u32 i = 0; i < 3000000; i++) {}
        leave(9);
    }
    int status = 0;
    sword got;
    do got = wait_for(pid, &status, WNOHANG); while (got == 0);
    number("spun", got == pid);
    number("status", status);
}

static void killed(void) {
    sword pid = fork_process();
    if (pid == 0) {
        *(volatile int *)0 = 1;
        leave(0);
    }
    int status = 0;
    wait_for(pid, &status, 0);
    number("signal", status & 0x7F);
}

static int set_by_kernel, seen_by_child;

static void ids(void) {
    seen_by_child = 0;
    sword pid = call5(CALL_CLONE, SIGCHLD | CHILD_SETTID | CHILD_CLEARTID | PARENT_SETTID, 0, (word)&set_by_kernel, 0, (word)&seen_by_child);
    if (pid == 0) {
        number("child tid", seen_by_child == call3(CALL_GETPID, 0, 0, 0));
        leave(0);
    }
    reap(pid);
    number("parent tid", set_by_kernel == pid);
    number("parent copy", seen_by_child);
}

#ifndef __aarch64__
static void old(void) {
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) leave(3);
    int status = 0;
    number("waited", call3(CALL_WAITPID, (word)pid, (word)&status, 0) == pid);
    number("status", status);
}
#endif

static void orphan(void) {
    sword pid = fork_process();
    if (pid == 0) {
        for (volatile u32 i = 0; i < 2000000; i++) {}
        text("orphan\n");
        leave(5);
    }
    leave(4);
}

static void exec(char **environment) {
    sword pid = fork_process();
    if (pid == 0) {
        const char *arguments[] = {"process", "executed", 0};
        number("failed", call3(CALL_EXECVE, (word)"/proc/self/exe", (word)arguments, (word)environment));
        leave(1);
    }
    reap(pid);
}

int start(word *stack) {
    word count = stack[0];
    char **words = (char **)(stack + 1);
    const char *scene = count > 1 ? words[1] : "";
    if (same(scene, "basic")) basic();
    else if (same(scene, "memory")) memory();
    else if (same(scene, "files")) files();
    else if (same(scene, "tree")) tree();
    else if (same(scene, "many")) many();
    else if (same(scene, "spin")) spin();
    else if (same(scene, "killed")) killed();
    else if (same(scene, "ids")) ids();
    else if (same(scene, "orphan")) orphan();
    else if (same(scene, "exec")) exec(words + count + 1);
    else if (same(scene, "executed")) text("executed\n");
#ifndef __aarch64__
    else if (same(scene, "old")) old();
#endif
    else return 2;
    return 0;
}
