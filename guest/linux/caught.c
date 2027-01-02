// シグナルを関数で受ける場面を引数の名前で一つ動かし、番地に依らない事実を書く。i386 だけ (Arm64 は何も書かない)。
#include "linux.h"

#ifndef __aarch64__

enum { SA_RESTART = 0x10000000, SA_NOCLDWAIT = 2, CALL_FORK = 2, CALL_WAITPID = 7, CALL_PAUSE = 29, CALL_SIGPENDING = 176, CALL_SIGSUSPEND = 179, CALL_OLD_SIGSUSPEND = 72 };
enum { SIGILL = 4, SIGTRAP = 5, SIGFPE = 8, SIGSEGV = 11, SIGPIPE = 13, CHLD = 17, SIG_USR = 10 };
enum { SA_SIGINFO = 4, SA_RESTORER = 0x04000000, SA_ONSTACK = 0x08000000, SA_NODEFER = 0x40000000 };
#define SA_RESETHAND 0x80000000u
enum { CALL_PIPE = 42, CALL_CLOSE = 6 };

struct action { word handler, flags, restorer; u32 mask[2]; };
struct context { u32 gs, fs, es, ds, di, si, bp, sp, bx, dx, cx, ax, trap, error, ip, cs, flags, sp_at_signal, ss, state, old_mask, cr2; };
struct user_context { u32 flags, link, stack_sp, stack_flags, stack_size; struct context machine; u32 mask[2]; };
struct info { int number, error, code; u32 first, second; };

__asm__(".globl restore_detailed\nrestore_detailed:\n mov $173, %eax\n int $0x80\n");
__asm__(".globl restore_plain\nrestore_plain:\n pop %eax\n mov $119, %eax\n int $0x80\n");
void restore_detailed(void);
void restore_plain(void);

static void line(const char *name, word value) { hex(name, value); }

static void act(int signal, word handler, u32 flags, u32 mask) {
    struct action new = {handler, flags | SA_RESTORER, (word)(flags & SA_SIGINFO ? restore_detailed : restore_plain), {mask, 0}};
    if (call4(SYS_rt_sigaction, (word)signal, (word)&new, 0, 8)) leave(101);
}

static u32 blocked(void) {
    u32 set[2] = {0, 0};
    if (call4(SYS_rt_sigprocmask, 0, 0, (word)set, 8)) leave(102);
    return set[0];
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
    line("blocked", blocked());
    line("before", user->mask[0]);
    line("aligned", ((word)__builtin_frame_address(0) + 8) % 16);
}

static void on_fault(int signal, struct info *info, struct user_context *user) {
    report(signal, info, user);
    line("address is cr2", info->first == user->machine.cr2);
    line("address offset", info->first - fault_page);
    if (signal == SIGSEGV && fault_page && call3(SYS_mprotect, fault_page, 4096, 3)) leave(104);
    if (resume_at) user->machine.ip = resume_at;
}

static void segmentation(void) {
    act(SIGSEGV, (word)on_fault, SA_SIGINFO, 1u << (SIG_USR - 1));
    // 使っていない番地。
    fault_page = 0;
    resume_at = 0;
    word page = map(0, 4096, 0, 0x22, (word)-1);
    fault_page = page;
    *(volatile int *)(page + 8) = 42;
    line("written", (word)*(volatile int *)(page + 8));
    // 読めるページへの書き込み。
    if (call3(SYS_mprotect, page, 4096, 1)) leave(105);
    line("read", (word)*(volatile int *)(page + 8));
    *(volatile int *)(page + 12) = 7;
    line("after", (word)*(volatile int *)(page + 12));
    line("blocked", blocked());
}

static void arithmetic(void) {
    act(SIGFPE, (word)on_fault, SA_SIGINFO, 0);
    act(SIGILL, (word)on_fault, SA_SIGINFO, 0);
    act(SIGTRAP, (word)on_fault, SA_SIGINFO, 0);
    fault_page = 0;
    word result = 0;
    // 0 で割る: 命令の次の番地へ移る。
    __asm__ volatile("movl $1f, %0\n" : "=m"(resume_at));
    __asm__ volatile("xor %%edx, %%edx\n mov $1, %%eax\n xor %%ecx, %%ecx\n div %%ecx\n1:\n" : : : "eax", "ecx", "edx", "memory");
    line("after divide", 1);
    __asm__ volatile("movl $1f, %0\n" : "=m"(resume_at));
    __asm__ volatile("ud2\n1:\n" : : : "memory");
    line("after undefined", 1);
    resume_at = 0;
    __asm__ volatile("int3\n mov $5, %0\n" : "=r"(result) : : "memory");
    line("after breakpoint", result);
}

// 関数が x87 と SSE を使っても、戻れば元のまま。sigcontext を書き替えた値は、戻った先のもの。
static void on_plain(int signal) {
    double one = 1;
    volatile double other = one * 3;
    (void)other;
    u32 control = 0x0C7F;
    __asm__ volatile("fninit\n fldcw %0\n fldz\n pxor %%xmm1, %%xmm1\n" : : "m"(control));
    // 枠の引数の後ろが sigcontext (戻り先・番号の次)。
    volatile struct context *context = (volatile struct context *)((word *)__builtin_frame_address(0) + 3);
    line("plain", (word)signal);
    line("plain ax", context->ax);
    line("plain blocked", blocked());
    context->si = 0x1234;
    context->ip += 2;
}

static void state(void) {
    act(SIGILL, (word)on_plain, 0, 1u << (SIG_USR - 1));
    u32 control = 0x027F, after = 0, si = 0;
    double value = 0, kept = 2.5;
    u32 vector[4] = {1, 2, 3, 4}, back[4] = {0, 0, 0, 0};
    __asm__ volatile("fninit\n fldcw %[control]\n fldl %[kept]\n movups %[vector], %%xmm1\n mov $77, %%eax\n xor %%esi, %%esi\n ud2\n"
                     " fnstcw %[after]\n fstpl %[value]\n movups %%xmm1, %[back]\n"
                     : [after] "=m"(after), [value] "=m"(value), [back] "=m"(back), "=S"(si)
                     : [control] "m"(control), [kept] "m"(kept), [vector] "m"(vector)
                     : "eax", "memory");
    line("control", after & 0xFFFF);
    line("value", (word)(value * 2));
    line("vector", back[0] + back[1] * 10 + back[2] * 100 + back[3] * 1000);
    line("si", si);
    line("blocked", blocked());
}

static char alternate[16384] __attribute__((aligned(16)));
static volatile int depth;

struct stack { word start; u32 flags, size; };

static void on_nested(int signal, struct info *info, struct user_context *user) {
    int here;
    line("depth", (word)depth);
    line("on alternate", (word)&here >= (word)alternate && (word)&here < (word)alternate + sizeof alternate);
    line("saved flags", user->stack_flags);
    line("saved size", user->stack_size);
    struct stack current = {0, 0, 0};
    call3(SYS_sigaltstack, 0, (word)&current, 0);
    line("state", current.flags);
    line("blocked", blocked());
    line("handler", action_handler(signal) != 0);
    if (depth++ == 0) {
        __asm__ volatile("ud2\n");
    }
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
    line("sender is me", info->first == (u32)call3(SYS_getpid, 0, 0, 0));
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
    __asm__ volatile("mov $16, %esp\n ud2\n");
}

// 戻れない枠は SIGSEGV。
static void broken(void) {
    text("broken\n");
    __asm__ volatile("mov $16, %esp\n mov $173, %eax\n int $0x80\n");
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
    line("child status", ((const u32 *)info)[5]);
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
    sword got = call3(CALL_WAITPID, (word)pid, (word)&status, 0);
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

// (親が知らせを受け取り終えてから書く)
static void on_continue(int signal) {
    sword wait[2] = {0, 200000000};
    call3(SYS_nanosleep, (word)wait, 0, 0);
    line("resumed", (word)signal);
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
    act(CHLD, (word)on_child, SA_SIGINFO, 0);
    first = child(100, 1, 0);
    second = child(300, 2, 0);
    line("wait", (word)call3(CALL_WAITPID, (word)second, 0, 0));
    reap(second);
    reap(first);
}

enum { SYS_newselect = 142, SYS_pselect6 = 308, SYS_pselect6_time64 = 413, SYS_dup2_to = 63 };

// 6 引数の呼び出し (下の futex の節と同じもの)。
sword six(word number, word first, word second, word third, word fourth, word fifth, word sixth);

static void reap(sword pid);

struct fds { u32 words[8]; };
struct wide_time { long long seconds, nanos; };
struct mask_pair { word mask, size; };

static void show(const char *name, sword answer, const struct fds *sets) {
    line(name, (word)answer);
    for (int set = 0; set < 3; set++) {
        for (int at = 0; at < 8; at++) {
            if (sets[set].words[at]) {
                line(" set", (word)set);
                line(" word", (word)at);
                line(" bits", sets[set].words[at]);
            }
        }
    }
}

static void mark(struct fds *set, int fd) { set->words[fd / 32] |= 1u << (fd % 32); }

static void clear(struct fds *sets) {
    for (int set = 0; set < 3; set++) for (int at = 0; at < 8; at++) sets[set].words[at] = 0;
}

// `read`・`write` (負なら無し) を、待たずに三つの呼び方で調べる。`except` は例外の集合にも入れる。
static void probe(const char *name, int count, int read, int write, int except) {
    for (int form = 0; form < 3; form++) {
        struct fds sets[3];
        clear(sets);
        if (read >= 0) mark(&sets[0], read);
        if (write >= 0) mark(&sets[1], write);
        if (except >= 0) mark(&sets[2], except);
        sword now[2] = {0, 0};
        struct wide_time wide = {0, 0};
        sword answer;
        if (form == 0) {
            answer = call5(SYS_newselect, (word)count, (word)&sets[0], (word)&sets[1], (word)&sets[2], (word)now);
        } else {
            answer = six(form == 1 ? SYS_pselect6 : SYS_pselect6_time64, (word)count, (word)&sets[0], (word)&sets[1], (word)&sets[2], form == 1 ? (word)now : (word)&wide, 0);
        }
        show(name, answer, sets);
    }
}

static void selected_fresh(void);

// 表の大きさは親から引き継ぐので、3 から上を閉じてから分かれた子 (表は 64) で調べる。
static void selected(void) {
    call3(SYS_close_range, 3, (word)-1, 0);
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        selected_fresh();
        leave(0);
    }
    reap(pid);
}

static void selected_fresh(void) {
    if (call3(CALL_PIPE, (word)ends, 0, 0)) leave(130);
    int in = ends[0], out = ends[1];
    probe("empty", 16, in, -1, -1);
    probe("writable", 16, in, out, in);
    line("write", (word)call3(SYS_write, (word)out, (word)"x", 1));
    probe("readable", 16, in, out, -1);
    probe("wrong sides", 16, out, in, -1);
    probe("nothing", 0, -1, -1, -1);
    probe("below the count", out, in, out, -1);
    // 表の大きさ (64) より上のビットは見ない。表が広がれば見る。
    probe("beyond the table", 256, 150, in, -1);
    probe("closed", 256, 40, -1, -1);
    line("moved", (word)call3(SYS_dup2_to, (word)in, 70, 0));
    probe("grown", 256, 70, 150, -1);
    probe("closed in the grown table", 256, 100, -1, -1);
    line("negative", (word)call5(SYS_newselect, (word)-1, 0, 0, 0, 0));
    line("bad set", (word)call5(SYS_newselect, 16, 8, 0, 0, 0));
    line("bad time", (word)call5(SYS_newselect, 0, 0, 0, 0, 8));
    sword negative[2] = {-1, 0};
    line("negative time", (word)call5(SYS_newselect, 0, 0, 0, 0, (word)negative));
    sword carried[2] = {0, 1030000};
    line("carried", (word)call5(SYS_newselect, 0, 0, 0, 0, (word)carried));
    line("carried left", (word)(carried[0] | carried[1]));
    sword bad[2] = {0, 1000000000};
    line("bad nanoseconds", (word)six(SYS_pselect6, 0, 0, 0, 0, (word)bad, 0));
    u32 none[2] = {0, 0};
    struct mask_pair pair = {(word)none, 4};
    line("bad mask size", (word)six(SYS_pselect6, 0, 0, 0, 0, 0, (word)&pair));
    line("bad mask pair", (word)six(SYS_pselect6_time64, 0, 0, 0, 0, 0, 8));
    // 時間が残っていれば、残りを書く。
    struct fds sets[3];
    clear(sets);
    mark(&sets[0], in);
    sword some[2] = {5, 0};
    show("early", call5(SYS_newselect, 16, (word)&sets[0], (word)&sets[1], (word)&sets[2], (word)some), sets);
    line("early left", some[0] == 4 || some[0] == 5);
    // 閉じた相手。
    call3(CALL_CLOSE, (word)out, 0, 0);
    char byte;
    call3(SYS_read, (word)in, (word)&byte, 1);
    probe("ended", 16, in, -1, -1);
    probe("ended for writing", 16, -1, in, in);
    if (call3(CALL_PIPE, (word)ends, 0, 0)) leave(131);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    probe("broken", 16, ends[1], ends[1], ends[1]);
}

// select を、他のプロセスの書き込みとシグナルが終わらせる。
static void selected_signals(void) {
    if (call3(CALL_PIPE, (word)ends, 0, 0)) leave(132);
    struct fds sets[3];
    clear(sets);
    mark(&sets[0], ends[0]);
    act(CHLD, (word)on_child, SA_SIGINFO | SA_RESTART, 0);
    sword pid = child(100, 0, 0);
    sword wanted[2] = {2, 0};
    show("interrupted", call5(SYS_newselect, 16, (word)&sets[0], (word)&sets[1], (word)&sets[2], (word)wanted), sets);
    line("seconds left", (word)wanted[0]);
    reap(pid);
    // 待つ間だけシグナルを止めれば、書き込みで終わる。
    u32 held[2] = {1u << (CHLD - 1), 0};
    struct mask_pair pair = {(word)held, 8};
    struct wide_time wide = {2, 0};
    pid = child(100, 0, 1);
    show("masked", six(SYS_pselect6_time64, 16, (word)&sets[0], (word)&sets[1], (word)&sets[2], (word)&wide, (word)&pair), sets);
    line("seconds left", (word)wide.seconds);
    reap(pid);
    // 子が終わるだけなら、時間まで待つ。
    char byte;
    call3(SYS_read, (word)ends[0], (word)&byte, 1);
    sword pair_time[2] = {0, 300000000};
    pid = child(100, 0, 0);
    show("timed out", six(SYS_pselect6, 16, (word)&sets[0], (word)&sets[1], (word)&sets[2], (word)pair_time, (word)&pair), sets);
    line("left", (word)(pair_time[0] | pair_time[1]));
    reap(pid);
}

// 名前つきパイプの相手を待つ open を、シグナルが中断する。
static void named(void) {
    enum { CALL_MKNOD = 14, CALL_UNLINK = 10, NONBLOCK = 0x800 };
    static const char path[] = "caught_fifo";
    line("made", (word)call3(CALL_MKNOD, (word)path, 0010600, 0));
    act(CHLD, (word)on_child, SA_SIGINFO, 0);
    sword first = child(100, 0, 0);
    line("open", (word)call3(SYS_open, (word)path, 0, 0));
    reap(first);
    // (中断した open は何も開いていないので、読む側は居ない)
    line("without reader", (word)call3(SYS_open, (word)path, 1 | NONBLOCK, 0));
    act(CHLD, (word)on_child, SA_SIGINFO | SA_RESTART, 0);
    first = child(100, 0, 0);
    sword writer = call3(CALL_FORK, 0, 0, 0);
    if (writer == 0) {
        struct timespec wait = {0, 300000000};
        call3(SYS_nanosleep, (word)&wait, 0, 0);
        int fd = (int)call3(SYS_open, (word)path, 1, 0);
        call3(SYS_write, (word)fd, (word)"x", 1);
        call3(SYS_nanosleep, (word)&wait, 0, 0);
        leave(0);
    }
    int fd = (int)call3(SYS_open, (word)path, 0, 0);
    line("opened", fd >= 0);
    char byte = 0;
    line("read", (word)call3(SYS_read, (word)fd, (word)&byte, 1));
    line("byte", (word)byte);
    reap(first);
    reap(writer);
    line("removed", (word)call3(CALL_UNLINK, (word)path, 0, 0));
}

// 子が止まって続くことを知らせる SIGCHLD と、続いた子の中断した read。
static void stopped(void) {
    enum { CALL_KILL_PROCESS = 37, UNTRACED = 2, FOLLOWED = 8, CONT_SIGNAL = 18, STOP_SIGNAL = 19, NO_STOP = 1 };
    int pipes[2];
    if (call3(CALL_PIPE, (word)pipes, 0, 0)) leave(108);
    act(CHLD, (word)on_child, SA_SIGINFO | SA_RESTART, 0);
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        act(CONT_SIGNAL, (word)on_continue, 0, 0);
        char byte = 0;
        line("interrupted", (word)call3(SYS_read, (word)pipes[0], (word)&byte, 1));
        leave(4);
    }
    struct timespec wait = {0, 100000000};
    call3(SYS_nanosleep, (word)&wait, 0, 0);
    int status = 0;
    call3(CALL_KILL_PROCESS, (word)pid, STOP_SIGNAL, 0);
    line("stopped", call3(CALL_WAITPID, (word)pid, (word)&status, UNTRACED) == pid);
    line("how", (word)status);
    call3(CALL_KILL_PROCESS, (word)pid, CONT_SIGNAL, 0);
    // (続いた知らせは、子が動き出したときに届き、この眠りを中断する)
    call3(SYS_nanosleep, (word)&wait, 0, 0);
    line("continued", call3(CALL_WAITPID, (word)pid, (word)&status, FOLLOWED) == pid);
    line("how", (word)status);
    reap(pid);
    // SA_NOCLDSTOP なら、止まることは知らせない。
    act(CHLD, (word)on_child, SA_SIGINFO | SA_RESTART | NO_STOP, 0);
    pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        call3(CALL_KILL_PROCESS, (word)call3(SYS_getpid, 0, 0, 0), STOP_SIGNAL, 0);
        leave(5);
    }
    line("stopped", call3(CALL_WAITPID, (word)pid, (word)&status, UNTRACED) == pid);
    line("handled", (word)children);
    call3(CALL_KILL_PROCESS, (word)pid, CONT_SIGNAL, 0);
    reap(pid);
}

static void held(void) {
    act(CHLD, (word)on_child, SA_SIGINFO, 0);
    u32 set[2] = {1u << (CHLD - 1), 0}, none[2] = {0, 0}, waiting[2] = {9, 9};
    call4(SYS_rt_sigprocmask, 0, (word)set, 0, 8);
    reap(child(0, 0, 0));
    line("handled", (word)children);
    line("pending answer", (word)call3(CALL_SIGPENDING, (word)waiting, 8, 0));
    line("pending", waiting[0]);
    line("long pending", (word)call3(CALL_SIGPENDING, (word)waiting, 16, 0));
    call4(SYS_rt_sigprocmask, 1, (word)set, 0, 8);
    line("handled", (word)children);
    // 止めたまま待って、届いたら起きる。起きた後の並びは、待つ前のもの。
    call4(SYS_rt_sigprocmask, 0, (word)set, 0, 8);
    sword pid = child(20, 0, 0);
    line("suspend", (word)call3(CALL_SIGSUSPEND, (word)none, 8, 0));
    line("blocked", blocked());
    reap(pid);
    pid = child(20, 0, 0);
    line("old suspend", (word)call3(CALL_OLD_SIGSUSPEND, 0, 0, 0));
    reap(pid);
    call4(SYS_rt_sigprocmask, 1, (word)set, 0, 8);
    pid = child(20, 0, 0);
    line("pause", (word)call3(CALL_PAUSE, 0, 0, 0));
    reap(pid);
}

static void forgotten(void) {
    act(CHLD, 1, 0, 0);
    sword pid = child(10, 0, 0);
    line("ignored wait", (word)call3(CALL_WAITPID, (word)pid, 0, 0));
    act(CHLD, (word)on_child, SA_SIGINFO | SA_NOCLDWAIT, 0);
    pid = child(10, 0, 0);
    line("unkept wait", (word)call3(CALL_WAITPID, (word)pid, 0, 0));
    line("handled", (word)children);
}

// struct rusage は 18 語 (利用者の時間の秒とマイクロ秒、システム、最大のメモリ …)。
static sword usage[18];
static sword times[4];

// 4 MiB の全てのページに書く。Linux の最大のメモリは CPU ごとにまとめて数えるので、小さい量は 0 になる。
static volatile char bulk[4 << 20];

static void work(void) {
    for (int at = 0; at < (int)sizeof bulk; at += 4096) bulk[at] = 1;
    for (volatile int i = 0; i < 100000; i++) {
    }
}

// Linux は短い実行の時間を利用者とシステムのどちらに数えるかを決めないので、和を比べる。
static void counted(void) {
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        work();
        leave(4);
    }
    int status = -1;
    line("waited", call4(114, (word)pid, (word)&status, 0, (word)usage) == pid);
    line("how", (word)status);
    line("time", (usage[0] + usage[2]) * 1000000 + usage[1] + usage[3] > 0);
    line("memory", usage[4] >= 2048);
    line("zeros", usage[5] + usage[6] + usage[7] + usage[10] + usage[11] + usage[12] + usage[13] + usage[15]);
    line("self", (word)call3(77, 0, (word)usage, 0));
    work();
    line("self again", (word)call3(77, 0, (word)usage, 0));
    line("self memory", usage[4] >= 2048);
    line("children", (word)call3(77, (word)-1, (word)usage, 0));
    line("children time", (usage[0] + usage[2]) * 1000000 + usage[1] + usage[3] > 0);
    line("bad who", (word)call3(77, 5, (word)usage, 0));
    line("bad address", (word)call3(77, 0, 16, 0));
    line("times", call3(43, (word)times, 0, 0) != -1);
    line("times children", times[2] >= 0);
    line("times system", times[1] >= 0);
    line("times address", (word)call3(43, 16, 0, 0));
    // 書けない番地への使った量は EFAULT (子は受け取ったことになる)。
    pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) leave(0);
    line("unwritable", (word)call4(114, (word)pid, 0, 0, 16));
    line("gone", (word)call3(CALL_WAITPID, (word)pid, 0, 0));
}

enum { CALL_KILL = 37, CALL_GETPID = 20, CALL_TKILL = 238, CALL_TGKILL = 270, SIGKILL_NUMBER = 9, SIGTERM_NUMBER = 15, CONT = 18, TSTP = 20, REALTIME = 35 };

static void on_sent(int signal, struct info *info, struct user_context *user) {
    (void)user;
    line("got", (word)signal);
    line("code", (word)info->code);
    // si_pid は送ったプロセス (自分か親)。
    line("from self", info->first == (u32)call3(CALL_GETPID, 0, 0, 0));
    line("from parent", info->first == (u32)call3(SYS_getppid, 0, 0, 0));
}

static void kill_line(const char *name, word number, word a, word b, word c) {
    line(name, (word)call3(number, a, b, c));
}

// 子の終わり方を書く。
static void finished(sword pid) {
    int status = -1;
    line("waited", call3(CALL_WAITPID, (word)pid, (word)&status, 0) == pid);
    line("status", (word)status);
}

static void sent(void) {
    word self = (word)call3(CALL_GETPID, 0, 0, 0);
    act(SIG_USR, (word)on_sent, SA_SIGINFO, 0);
    act(SIGTERM_NUMBER, (word)on_sent, SA_SIGINFO, 0);
    act(REALTIME, (word)on_sent, SA_SIGINFO, 0);
    kill_line("self", CALL_KILL, self, SIG_USR, 0);
    kill_line("thread", CALL_TKILL, self, SIG_USR, 0);
    kill_line("thread group", CALL_TGKILL, self, self, SIG_USR);
    kill_line("probe", CALL_KILL, self, 0, 0);
    kill_line("ignored by default", CALL_KILL, self, CONT, 0);
    kill_line("bad signal", CALL_KILL, self, 65, 0);
    kill_line("nobody", CALL_KILL, 999999, 65, 0);
    kill_line("nobody thread", CALL_TKILL, 999999, 0, 0);
    kill_line("other group", CALL_TGKILL, 999999, self, 0);
    kill_line("zero thread", CALL_TKILL, 0, 0, 0);
    kill_line("negative group", CALL_TGKILL, (word)-1, self, 0);
    kill_line("bad thread signal", CALL_TGKILL, self, self, 65);
    // 止めている間に送ったシグナル: 実時間でないものは一つ、実時間は送った数だけ。番号の小さい順に積むので、大きい方が先に走る。
    u32 set[2] = {1u << (SIG_USR - 1) | 1u << (SIGTERM_NUMBER - 1), 1u << (REALTIME - 33)}, waiting[2] = {0, 0};
    call4(SYS_rt_sigprocmask, 0, (word)set, 0, 8);
    kill_line("held", CALL_KILL, self, REALTIME, 0);
    kill_line("held", CALL_KILL, self, SIGTERM_NUMBER, 0);
    kill_line("held", CALL_TKILL, self, SIG_USR, 0);
    kill_line("held", CALL_KILL, self, SIG_USR, 0);
    kill_line("held", CALL_TGKILL, self, self, REALTIME);
    call3(CALL_SIGPENDING, (word)waiting, 8, 0);
    line("pending", waiting[0]);
    line("pending high", waiting[1]);
    call4(SYS_rt_sigprocmask, 1, (word)set, 0, 8);
    // 子へ: 受け取って終わる、既定の動作で終わる、終わった後、受け取った後。
    call4(SYS_rt_sigprocmask, 0, (word)set, 0, 8);
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        u32 none[2] = {0, 0};
        call3(CALL_SIGSUSPEND, (word)none, 8, 0);
        leave(3);
    }
    // 子が書くので、親は子が終わってから書く。
    sword answer = call3(CALL_KILL, (word)pid, SIG_USR, 0);
    int status = -1;
    sword waited = call3(CALL_WAITPID, (word)pid, (word)&status, 0);
    line("to child", (word)answer);
    line("waited", waited == pid);
    line("status", (word)status);
    call4(SYS_rt_sigprocmask, 1, (word)set, 0, 8);
    int ends[2];
    if (call3(CALL_PIPE, (word)ends, 0, 0)) leave(109);
    pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        char byte;
        call3(SYS_read, (word)ends[0], (word)&byte, 1);
        leave(3);
    }
    kill_line("kill blocked child", CALL_KILL, (word)pid, SIGKILL_NUMBER, 0);
    finished(pid);
    pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        call3(CALL_PAUSE, 0, 0, 0);
        leave(3);
    }
    kill_line("real-time default", CALL_KILL, (word)pid, REALTIME + 1, 0);
    finished(pid);
    pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) leave(5);
    struct timespec pause = {0, 100000000};
    call3(SYS_nanosleep, (word)&pause, 0, 0);
    kill_line("to ended", CALL_KILL, (word)pid, SIGKILL_NUMBER, 0);
    finished(pid);
    kill_line("to reaped", CALL_KILL, (word)pid, 0, 0);
    // 既定の動作で自分が終わる。
    kill_line("end", CALL_KILL, self, SIGTERM_NUMBER + 1, 0);
}

enum { CALL_SETPGID = 57, CALL_GETPGRP = 65, CALL_SETSID = 66, CALL_GETPGID = 132, CALL_GETSID = 147, CALL_EXECVE = 11, CALL_DUP2 = 63, READY = 100, GO = 101 };

static void join(const char *name, word process, word group) {
    line(name, (word)call3(CALL_SETPGID, process, group, 0));
}

// 親が書く 1 バイトを待ってから終わる子。
static sword holding(int *go, int code) {
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        char byte;
        call3(SYS_read, (word)go[0], (word)&byte, 1);
        leave(code);
    }
    return pid;
}

static void collect(const char *name, word who) {
    int status = -1;
    sword answer = call3(CALL_WAITPID, who, (word)&status, 0);
    line(name, answer > 0 ? 1 : (word)answer);
    line("status", answer > 0 ? (word)status : 0);
}

// 実行するファイルを入れ替えた子: 入れ替えたことを知らせて、親を待つ。
static void waiter(void) {
    char byte = 1;
    call3(SYS_write, READY, (word)&byte, 1);
    call3(SYS_read, GO, (word)&byte, 1);
}

static void grouped(void) {
    word self = (word)call3(CALL_GETPID, 0, 0, 0);
    line("new session", (word)call3(CALL_SETSID, 0, 0, 0) == self);
    line("group", (word)call3(CALL_GETPGRP, 0, 0, 0) == self);
    line("session", (word)call3(CALL_GETSID, 0, 0, 0) == self);
    line("twice", (word)call3(CALL_SETSID, 0, 0, 0));
    join("leader", 0, 0);
    join("negative", 0, (word)-1);
    join("nobody", 999999, 0);
    line("nobody group", (word)call3(CALL_GETPGID, 999999, 0, 0));
    line("nobody session", (word)call3(CALL_GETSID, 999999, 0, 0));
    int go[2], ready[2], back[2];
    if (call3(CALL_PIPE, (word)go, 0, 0) || call3(CALL_PIPE, (word)ready, 0, 0) || call3(CALL_PIPE, (word)back, 0, 0)) leave(110);
    char byte = 1;
    sword first = holding(go, 1), second = holding(go, 2);
    join("no such group", (word)first, 999999);
    join("new group", (word)first, (word)first);
    join("joined", (word)second, (word)first);
    line("group of child", (word)call3(CALL_GETPGID, (word)second, 0, 0) == (word)first);
    line("session of child", (word)call3(CALL_GETSID, (word)second, 0, 0) == self);
    // 自分のグループの子だけを待つと、当たる子は無い。
    collect("own group", 0);
    line("kill group", (word)call3(CALL_KILL, (word)-first, SIGTERM_NUMBER, 0));
    collect("group", (word)-first);
    collect("group", (word)-first);
    collect("empty group", (word)-first);
    line("kill empty", (word)call3(CALL_KILL, (word)-first, 0, 0));
    line("kill empty bad", (word)call3(CALL_KILL, (word)-first, 65, 0));
    line("kill own bad", (word)call3(CALL_KILL, 0, 65, 0));
    act(SIG_USR, (word)on_sent, SA_SIGINFO, 0);
    line("kill own", (word)call3(CALL_KILL, 0, SIG_USR, 0));
    // 終わって受け取られていない子は、グループに残る。
    sword ended = holding(go, 3);
    join("to ended", (word)ended, (word)ended);
    call3(SYS_write, (word)go[1], (word)&byte, 1);
    struct timespec pause = {0, 100000000};
    call3(SYS_nanosleep, (word)&pause, 0, 0);
    line("ended group", (word)call3(CALL_GETPGID, (word)ended, 0, 0) == (word)ended);
    line("ended kill", (word)call3(CALL_KILL, (word)-ended, 0, 0));
    collect("ended", (word)-ended);
    // 子が親を移すことはできない。
    sword child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        join("parent", self, 0);
        line("new session in child", (word)call3(CALL_SETSID, 0, 0, 0) > 0);
        call3(SYS_write, (word)ready[1], (word)&byte, 1);
        call3(SYS_read, (word)back[0], (word)&byte, 1);
        leave(4);
    }
    call3(SYS_read, (word)ready[0], (word)&byte, 1);
    join("other session", (word)child, self);
    call3(SYS_write, (word)back[1], (word)&byte, 1);
    collect("child", (word)child);
}

// 実行するファイルを入れ替えた子は、親がグループを移せない。
static void replaced(void) {
    int ready[2], back[2];
    if (call3(CALL_PIPE, (word)ready, 0, 0) || call3(CALL_PIPE, (word)back, 0, 0)) leave(110);
    char byte = 1;
    sword child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        call3(CALL_DUP2, (word)ready[1], READY, 0);
        call3(CALL_DUP2, (word)back[0], GO, 0);
        const char *arguments[] = {"caught", "waiter", 0};
        call3(CALL_EXECVE, (word)"/proc/self/exe", (word)arguments, 0);
        leave(111);
    }
    call3(SYS_read, (word)ready[0], (word)&byte, 1);
    join("executed", (word)child, (word)child);
    call3(SYS_write, (word)back[1], (word)&byte, 1);
    collect("any", (word)-1);
}

static volatile word rings;

static void on_alarm(int signal, struct info *info) {
    if (!rings++) {
        line("got", (word)signal);
        line("code", (word)info->code);
    }
}

// 実時間のタイマー: `alarm` と `setitimer` の SIGALRM が、眠り・読み・走っている最中に届く。
static void timers(void) {
    enum { ALARM = 14, CALL_ALARM = 27, CALL_SET = 104, CALL_GET = 105, CALL_NAP = 162 };
    static word timer[4], old[4], nap[2], rest[2];
    line("idle", (word)call3(CALL_ALARM, 0, 0, 0));
    act(ALARM, (word)on_alarm, SA_SIGINFO, 0);
    line("first", (word)call3(CALL_ALARM, 100, 0, 0));
    line("get", (word)call3(CALL_GET, 0, (word)timer, 0));
    line("once", timer[0] == 0 && timer[1] == 0);
    line("left", timer[2] == 99 || (timer[2] == 100 && timer[3] == 0));
    line("again", (word)call3(CALL_ALARM, 1, 0, 0));
    nap[0] = 5;
    line("slept", (word)call3(CALL_NAP, (word)nap, (word)rest, 0));
    line("rest", rest[0] == 3 || rest[0] == 4);
    line("rang", rings);

    // 読みを中断する。
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    char byte;
    rings = 0;
    timer[2] = 0;
    timer[3] = 20000;
    line("set", (word)call3(CALL_SET, 0, (word)timer, (word)old));
    line("old", old[2] == 0 && old[3] == 0);
    line("read", (word)call3(SYS_read, (word)ends[0], (word)&byte, 1));

    // 間隔をおいて繰り返す。
    rings = 0;
    timer[0] = 0;
    timer[1] = 10000;
    timer[3] = 10000;
    call3(CALL_SET, 0, (word)timer, 0);
    while (rings < 5) call3(CALL_PAUSE, 0, 0, 0);
    static word off[4];
    call3(CALL_SET, 0, (word)off, (word)old);
    line("interval", old[0] == 0 && old[1] == 10000);
    call3(CALL_GET, 0, (word)old, 0);
    line("stopped", old[0] | old[1] | old[2] | old[3]);

    // システムコールをせずに走っていても届く。
    rings = 0;
    timer[1] = 0;
    timer[3] = 20000;
    call3(CALL_SET, 0, (word)timer, 0);
    while (!rings) {
    }
    line("spun", rings);

    line("no such timer", (word)call3(CALL_SET, 3, (word)timer, 0));
    line("no such timer", (word)call3(CALL_GET, 3, (word)old, 0));
    line("nowhere", (word)call3(CALL_GET, 0, 0, 0));
    line("unreadable", (word)call3(CALL_SET, 0, 16, 0));
    timer[3] = 1000000;
    line("microseconds", (word)call3(CALL_SET, 0, (word)timer, 0));
    line("nothing", (word)call3(CALL_SET, 0, 0, 0));

    // 写した子にタイマーは無い。処理する関数が無ければ、終わる。
    call3(CALL_ALARM, 100, 0, 0);
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        line("child", (word)call3(CALL_ALARM, 0, 0, 0));
        act(ALARM, 0, 0, 0);
        timer[3] = 10000;
        call3(CALL_SET, 0, (word)timer, 0);
        call3(CALL_PAUSE, 0, 0, 0);
        leave(3);
    }
    finished(pid);
    line("kept", (word)call3(CALL_ALARM, 0, 0, 0));
}

// futex の待ちと起こし。番号は i386 の futex と clock_gettime。
enum { CALL_FUTEX = 240, CALL_CLOCK = 265 };
enum { WAIT = 0, WAKE = 1, WAIT_BITSET = 9, WAKE_BITSET = 10, OWN = 128, REAL = 256 };

// 引数が 6 つのシステムコール (6 番目は ebp)。
sword six(word number, word first, word second, word third, word fourth, word fifth, word sixth);
__asm__(".globl six\nsix:\n push %ebp\n push %edi\n push %esi\n push %ebx\n mov 20(%esp), %eax\n mov 24(%esp), %ebx\n mov 28(%esp), %ecx\n mov 32(%esp), %edx\n mov 36(%esp), %esi\n mov 40(%esp), %edi\n mov 44(%esp), %ebp\n int $0x80\n pop %ebx\n pop %esi\n pop %edi\n pop %ebp\n ret\n");

static sword futex(volatile u32 *at, word op, word value, struct timespec *time, word bits) {
    return six(CALL_FUTEX, (word)at, op, value, (word)time, 0, bits);
}

// 待つ子。待ちの答えの符号を替えた値を終了コードにする。
static sword waiter_of(volatile u32 *at, word op, word bits) {
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        leave((int)-futex(at, op, *at, 0, bits));
    }
    return pid;
}

// 合わせて `wanted` 人を起こすまで繰り返し、起こした数を返す (子が待ち始める前に起こすと 0)。
static sword wake(volatile u32 *at, word op, word wanted, word bits) {
    sword total = 0;
    for (;;) {
        sword woken = futex(at, op, wanted - total, 0, bits);
        if (woken < 0) return woken;
        total += woken;
        if (total >= (sword)(wanted ? wanted : 1)) return total;
        sleep_for(1);
    }
}

static volatile u32 own = 5;

static void futexes(void) {
    struct timespec soon = {0, 10000000}, none = {0, 0}, past = {0, 1}, later;
    line("different", (word)futex(&own, WAIT | OWN, 6, 0, 0));
    line("timed out", (word)futex(&own, WAIT | OWN, 5, &soon, 0));
    line("no time", (word)futex(&own, WAIT, 5, &none, 0));
    line("past", (word)futex(&own, WAIT_BITSET | OWN, 5, &past, 1));
    line("past real", (word)futex(&own, WAIT_BITSET | OWN | REAL, 5, &past, 1));
    if (call3(CALL_CLOCK, 1, (word)&later, 0)) leave(120);
    later.seconds += 1;
    line("until", (word)futex(&own, WAIT_BITSET | OWN, 5, &later, 1));
    line("nobody", (word)futex(&own, WAKE | OWN, 100, 0, 0));
    volatile u32 *shared = (volatile u32 *)map(0, 4096, 3, 0x21, (word)-1);
    // 自分だけの命令の列と、旗の無い命令の列は別。
    sword child = waiter_of(shared, WAIT, 0);
    sleep_for(100);
    line("other queue", (word)futex(shared, WAKE | OWN, 100, 0, 0));
    line("woke", (word)wake(shared, WAKE, 1, 0));
    reap(child);
    // 印の重なる待ち手だけを起こす。
    sword first = waiter_of(shared, WAIT_BITSET, 1);
    sword second = waiter_of(shared + 1, WAIT_BITSET, 2);
    sleep_for(100);
    line("no bit", (word)futex(shared, WAKE_BITSET, 100, 0, 4));
    line("second", (word)wake(shared + 1, WAKE_BITSET, 1, 6));
    reap(second);
    // 0 人を頼んでも 1 人は起こす。
    line("zero", (word)wake(shared, WAKE, 0, 0));
    reap(first);
    // 頼んだ数まで起こす。
    sword children[3];
    for (int i = 0; i < 3; i++) children[i] = waiter_of(shared, WAIT, 0);
    line("two", (word)wake(shared, WAKE, 2, 0));
    line("rest", (word)wake(shared, WAKE, 1, 0));
    for (int i = 0; i < 3; i++) reap(children[i]);
    // 写した後の自分だけのメモリは、同じ番地でも別の列。
    child = call3(CALL_FORK, 0, 0, 0);
    if (child == 0) {
        sleep_for(100);
        leave((int)futex(&own, WAKE, 100, 0, 0));
    }
    struct timespec while_ = {0, 300000000};
    line("copied", (word)futex(&own, WAIT, 5, &while_, 0));
    reap(child);
    // 終わった待ち手は列に残らない。
    child = waiter_of(shared, WAIT, 0);
    sleep_for(100);
    line("killed", (word)call3(CALL_KILL, (word)child, 9, 0));
    reap(child);
    line("left", (word)futex(shared, WAKE, 100, 0, 0));
}

static void on_wake_signal(void) {}

// 待ちをシグナルが中断する。期限の無い待ちは SA_RESTART ならやり直す。
static void futex_signals(void) {
    volatile u32 *shared = (volatile u32 *)map(0, 4096, 3, 0x21, (word)-1);
    static const u32 flags[] = {0, SA_RESTART};
    for (int i = 0; i < 2; i++) {
        act(SIG_USR, (word)on_wake_signal, flags[i], 0);
        for (int timed = 0; timed < 2; timed++) {
            sword child = call3(CALL_FORK, 0, 0, 0);
            if (child == 0) {
                struct timespec long_ = {2, 0};
                leave((int)-futex(shared, WAIT, 0, timed ? &long_ : 0, 0));
            }
            sleep_for(100);
            line("sent", (word)call3(CALL_KILL, (word)child, SIG_USR, 0));
            sleep_for(100);
            line("woke", (word)futex(shared, WAKE, 1, 0, 0));
            reap(child);
        }
    }
}

enum { CALL_ROBUST = 311, DIED = 0x40000000 };
#define WAITERS 0x80000000u

// robust futex の並びの頭と要素。語は要素の次の 4 バイト。
struct held { struct held *next; volatile u32 word; };
struct list { struct held *first; sword offset; struct held *pending; };

static struct list robust_head;

static void guard(struct held *first, struct held *pending) {
    robust_head.first = first;
    robust_head.offset = 4;
    robust_head.pending = pending;
    line("guarded", (word)call3(CALL_ROBUST, (word)&robust_head, sizeof robust_head, 0));
}

static void robust(void) {
    struct held *shared = (struct held *)map(0, 4096, 3, 0x21, (word)-1);
    struct held *head = (struct held *)&robust_head;
    line("bad length", (word)call3(CALL_ROBUST, (word)&robust_head, 11, 0));
    // 持っている語、待ち手の居る語、他の持ち主の語、途中の持ち主の居ない語。
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        u32 self = (u32)call3(SYS_getpid, 0, 0, 0);
        shared[0].next = &shared[1];
        shared[1].next = &shared[2];
        shared[2].next = head;
        shared[0].word = self;
        shared[1].word = self | WAITERS;
        shared[2].word = 1;
        shared[3].word = 0;
        guard(&shared[0], &shared[3]);
        leave(0);
    }
    reap(pid);
    for (int index = 0; index < 4; index++) line("word", shared[index].word);
    // 待っている親は、子が持ったまま終わると起きる。
    shared[0].word = 0;
    pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        shared[0].next = head;
        guard(&shared[0], 0);
        shared[0].word = (u32)call3(SYS_getpid, 0, 0, 0) | WAITERS;
        sleep_for(100);
        leave(0);
    }
    while (!shared[0].word) sleep_for(1);
    line("woken", (word)futex(&shared[0].word, WAIT, shared[0].word, 0, 0));
    line("after death", shared[0].word);
    reap(pid);
    // 揃っていない語で並びをたどるのをやめ、写した子は並びを持たない。
    pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        u32 self = (u32)call3(SYS_getpid, 0, 0, 0);
        shared[0].next = head;
        shared[0].word = self;
        guard(&shared[0], 0);
        sword forked = call3(CALL_FORK, 0, 0, 0);
        if (forked == 0) {
            shared[0].word = (u32)call3(SYS_getpid, 0, 0, 0);
            shared[1].word = shared[0].word;
            leave(0);
        }
        reap(forked);
        line("not inherited", (shared[0].word & DIED) == 0);
        shared[0].word = self;
        robust_head.offset = 3;
        leave(0);
    }
    reap(pid);
    line("misaligned", (shared[0].word & DIED) == 0);
}

// 実行するファイルを入れ替えるときも、持ったままの語を印す。
static void robust_executed(void) {
    struct held *shared = (struct held *)map(0, 4096, 3, 0x21, (word)-1);
    struct held *head = (struct held *)&robust_head;
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        shared[0].next = head;
        shared[0].word = (u32)call3(SYS_getpid, 0, 0, 0);
        guard(&shared[0], 0);
        const char *arguments[] = {"caught", "none", 0};
        call3(CALL_EXECVE, (word)"/proc/self/exe", (word)arguments, 0);
        leave(112);
    }
    reap(pid);
    line("executed", shared[0].word);
}

// スレッドを作る旗の全て (VM・FS・FILES・SIGHAND・THREAD・SYSVSEM・SETTLS・PARENT_SETTID・CHILD_CLEARTID・CHILD_SETTID)。
#define THREAD_FLAGS 0x13D0F00u

enum { CALL_EXIT = 1, CALL_READ = 3, CALL_WRITE = 4, CALL_OPEN = 5, CALL_EXECVE_THREAD = 11, CALL_KILL_ANY = 37, CALL_GETPRIORITY = 96, CALL_SETPRIORITY = 97, CALL_GETUID = 199, CALL_GETTID = 224, CALL_SET_THREAD_AREA = 243, CALL_EXIT_GROUP = 252, CALL_SET_HOST_NAME = 74, CALL_UNSHARE_THREAD = 310, CALL_MESSAGE_GET = 399 };
enum { NEW_NAMES = 0x04000000, NEW_QUEUES = 0x08000000, NEW_USERS = 0x10000000 };

struct descriptor { u32 entry, base, limit, flags; };

// 新しいスタック `top` のスレッドを作り、子は `run` を呼んで、戻り値で exit する。
int spawn(u32 flags, void *top, u32 *parent_id, struct descriptor *local, u32 *child_id, int (*run)(void));
__asm__(".globl spawn\nspawn:\n"
        " push %ebx\n push %esi\n push %edi\n"
        " mov 20(%esp), %ecx\n sub $20, %ecx\n mov 36(%esp), %eax\n mov %eax, (%ecx)\n"
        " mov 16(%esp), %ebx\n mov 24(%esp), %edx\n mov 28(%esp), %esi\n mov 32(%esp), %edi\n"
        " mov $120, %eax\n int $0x80\n"
        " test %eax, %eax\n jnz 1f\n"
        " xor %ebp, %ebp\n pop %eax\n call *%eax\n mov %eax, %ebx\n mov $1, %eax\n int $0x80\n"
        "1: pop %edi\n pop %esi\n pop %ebx\n ret\n");

static char stacks[2][16384] __attribute__((aligned(16)));
static volatile u32 thread_word, parent_word, stage, seen_number, seen_process, seen_local, shared_value, handled_by, leader_word;
static u32 main_local = 11, thread_local = 22;
static int thread_pipe[2];
static struct descriptor local = {(u32)-1, 0, 0xFFFFF, 0x51};

static u32 own_number(void) { return (u32)call3(CALL_GETTID, 0, 0, 0); }

static u32 local_value(void) {
    u32 value;
    __asm__ volatile("movl %%gs:0, %0" : "=r"(value));
    return value;
}

// 語が `value` でなくなるまで待つ。
static void while_is(volatile u32 *word_, u32 value) {
    while (*word_ == value) futex(word_, WAIT, value, 0, 0);
}

static void set(volatile u32 *word_, u32 value) {
    *word_ = value;
    futex(word_, WAKE, 100, 0, 0);
}

// 終わったスレッドは、覚えた番地を 0 にして待ち手を起こす。
static void wait_thread(void) {
    u32 number;
    while ((number = thread_word)) futex(&thread_word, WAIT, number, 0, 0);
}

static int start_thread(int (*run)(void)) {
    return spawn(THREAD_FLAGS, stacks[0] + sizeof stacks[0], (u32 *)&parent_word, &local, (u32 *)&thread_word, run);
}

static void on_mark(int signal) {
    (void)signal;
    set(&handled_by, own_number());
}

static int worker(void) {
    seen_number = own_number();
    seen_process = (u32)call3(CALL_GETPID, 0, 0, 0);
    seen_local = local_value();
    shared_value = thread_word;
    if (call3(CALL_PIPE, (word)thread_pipe, 0, 0)) leave(120);
    call3(CALL_WRITE, (word)thread_pipe[1], (word) "x", 1);
    set(&stage, 1);
    while_is(&stage, 1);
    return 3;
}

// 特権の利用者がファイルを開くのは、sake が本物の答えを確かめていない使い方なので、そのときは読まない。
static int readable(void) { return call3(CALL_GETUID, 0, 0, 0) != 0; }

static void threads_line(const char *name) {
    if (!readable()) return;
    static char status[4096];
    sword fd = call3(CALL_OPEN, (word) "/proc/self/status", 0, 0);
    sword read_ = call3(CALL_READ, (word)fd, (word)status, sizeof status - 1);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    for (sword at = 0; at + 9 < read_; at++) {
        if (status[at] == 'T' && status[at + 1] == 'h' && status[at + 2] == 'r' && status[at + 8] == '\t') {
            line(name, (word)(status[at + 9] - '0'));
            return;
        }
    }
    line(name, 0);
}

static void threads(void) {
    u32 descriptor[4] = {(u32)-1, (u32)&main_local, 0xFFFFF, 0x51};
    if (call3(CALL_SET_THREAD_AREA, (word)descriptor, 0, 0)) leave(121);
    __asm__ volatile("movl %0, %%gs" : : "r"(descriptor[0] * 8 + 3));
    local.entry = descriptor[0];
    local.base = (u32)&thread_local;
    u32 pid = (u32)call3(CALL_GETPID, 0, 0, 0);
    line("own number", own_number() == pid);
    threads_line("alone");
    int tid = start_thread(worker);
    while_is(&stage, 0);
    line("made", tid > (int)pid);
    line("told parent", parent_word == (u32)tid);
    line("told child", shared_value == (u32)tid);
    line("number", seen_number == (u32)tid);
    line("process", seen_process == pid);
    line("child local", seen_local);
    line("parent local", local_value());
    threads_line("both");
    char byte = 0;
    line("shared read", (word)call3(CALL_READ, (word)thread_pipe[0], (word)&byte, 1));
    line("byte", (word)byte);
    line("same group", (word)call3(CALL_TGKILL, pid, (word)tid, 0));
    line("other group", (word)call3(CALL_TGKILL, (word)tid, (word)tid, 0));
    line("by kill", (word)call3(CALL_KILL_ANY, (word)tid, 0, 0));
    // nice 値はスレッドごと。
    line("renice", (word)call3(CALL_SETPRIORITY, 0, (word)tid, 5));
    line("thread nice", (word)call3(CALL_GETPRIORITY, 0, (word)tid, 0));
    line("main nice", (word)call3(CALL_GETPRIORITY, 0, 0, 0));
    set(&stage, 2);
    wait_thread();
    line("joined", thread_word);
    // 番地が 0 になるのは、スレッドが表から無くなるより前。
    while (call3(CALL_TGKILL, pid, (word)tid, 0) == 0) sleep_for(1);
    threads_line("after");
    line("gone", (word)call3(CALL_TGKILL, pid, (word)tid, 0));
}

static int waits_for_signals(void) {
    set(&stage, 1);
    while_is(&stage, 1);
    return 0;
}

// スレッドを指すシグナルと、長の止めているプロセスへのシグナル。
static void thread_signals(void) {
    u32 descriptor[4] = {(u32)-1, (u32)&main_local, 0xFFFFF, 0x51};
    if (call3(CALL_SET_THREAD_AREA, (word)descriptor, 0, 0)) leave(121);
    local.entry = descriptor[0];
    local.base = (u32)&thread_local;
    u32 pid = (u32)call3(CALL_GETPID, 0, 0, 0);
    act(SIG_USR, (word)on_mark, 0, 0);
    int tid = start_thread(waits_for_signals);
    while_is(&stage, 0);
    line("directed", (word)call3(CALL_TGKILL, pid, (word)tid, SIG_USR));
    while_is(&handled_by, 0);
    line("thread handled", handled_by == (u32)tid);
    handled_by = 0;
    line("to process", (word)call3(CALL_KILL_ANY, pid, SIG_USR, 0));
    while_is(&handled_by, 0);
    line("leader handled", handled_by == pid);
    handled_by = 0;
    u32 set_[2] = {1u << (SIG_USR - 1), 0};
    if (call4(SYS_rt_sigprocmask, 0, (word)set_, 0, 8)) leave(122);
    line("to blocked", (word)call3(CALL_KILL_ANY, pid, SIG_USR, 0));
    while_is(&handled_by, 0);
    line("other handled", handled_by == (u32)tid);
    set(&stage, 2);
    wait_thread();
}

static int ends_group(void) {
    return (int)call3(CALL_EXIT_GROUP, 7, 0, 0);
}

static int ends_by_signal(void) {
    u32 pid = (u32)call3(CALL_GETPID, 0, 0, 0);
    return (int)call3(CALL_TGKILL, pid, own_number(), 15);
}

static int outlives_leader(void) {
    // 長が終わると、覚えた番地が 0 になる。
    u32 number;
    while ((number = leader_word)) futex(&leader_word, WAIT, number, 0, 0);
    static char status[256];
    if (!readable()) return 5;
    // 覚えた番地が 0 になるのは、長がゾンビになるより前なので、様子が変わるまで読み直す。
    char found = 0;
    while (found != 'Z') {
        sword fd = call3(CALL_OPEN, (word) "/proc/self/stat", 0, 0);
        sword read_ = call3(CALL_READ, (word)fd, (word)status, sizeof status - 1);
        call3(CALL_CLOSE, (word)fd, 0, 0);
        for (sword at = 0; at + 2 < read_; at++) {
            if (status[at] == ')') found = status[at + 2];
        }
        sleep_for(1);
    }
    line("leader state", (word)found);
    threads_line("left");
    return 5;
}

static int holds_lock(void) {
    static struct list list;
    struct held *shared = (struct held *)shared_value;
    shared[0].next = (struct held *)&list;
    shared[0].word = own_number();
    list.first = &shared[0];
    list.offset = 4;
    if (call3(CALL_ROBUST, (word)&list, sizeof list, 0)) leave(123);
    return 0;
}

// 子のプロセスで `run` のスレッドを作り、長は終わりを待つ。親は終わり方を書く。
static void ended_by(int (*run)(void)) {
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        static volatile u32 never;
        if (start_thread(run) < 0) leave(124);
        while_is(&never, 0);
        leave(125);
    }
    reap(pid);
}

// 機械の名前と IPC の名前空間は、スレッドごとに移る。
static void outcome(const char *name, sword answer);
static void show_node(const char *title) {
    static char room[65 * 6];
    call3(SYS_uname, (word)room, 0, 0);
    outcome(title, same(room + 65, "outer") ? 1 : same(room + 65, "inner") ? 2 : 0);
}

static int queue_key;

static int renamed(void) {
    show_node("inherited");
    outcome("unshare", call3(CALL_UNSHARE_THREAD, NEW_NAMES | NEW_QUEUES, 0, 0));
    outcome("set", call3(CALL_SET_HOST_NAME, (word) "inner", 5, 0));
    show_node("inside");
    outcome("find inside", call3(CALL_MESSAGE_GET, (word)queue_key, 0, 0));
    return 0;
}

static void thread_names(void) {
    queue_key = 0x5a4b7777;
    outcome("unshare", call3(CALL_UNSHARE_THREAD, NEW_USERS | NEW_NAMES | NEW_QUEUES, 0, 0));
    outcome("set", call3(CALL_SET_HOST_NAME, (word) "outer", 5, 0));
    outcome("queue", call3(CALL_MESSAGE_GET, (word)queue_key, 01600, 0));
    u32 descriptor[4] = {(u32)-1, (u32)&main_local, 0xFFFFF, 0x51};
    if (call3(CALL_SET_THREAD_AREA, (word)descriptor, 0, 0)) leave(121);
    local.entry = descriptor[0];
    local.base = (u32)&thread_local;
    if (spawn(THREAD_FLAGS, stacks[0] + sizeof stacks[0], (u32 *)&thread_word, &local, (u32 *)&thread_word, renamed) < 0) leave(122);
    wait_thread();
    show_node("outside");
    outcome("find outside", call3(CALL_MESSAGE_GET, (word)queue_key, 0, 0));
}

static void thread_ends(void) {
    u32 descriptor[4] = {(u32)-1, (u32)&main_local, 0xFFFFF, 0x51};
    if (call3(CALL_SET_THREAD_AREA, (word)descriptor, 0, 0)) leave(121);
    local.entry = descriptor[0];
    local.base = (u32)&thread_local;
    ended_by(ends_group);
    ended_by(ends_by_signal);
    // 長が先に終わると、プロセスの終了コードは最後に終わったスレッドのもの。
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        leader_word = (u32)call3(SYS_set_tid_address, (word)&leader_word, 0, 0);
        if (start_thread(outlives_leader) < 0) leave(124);
        call3(CALL_EXIT, 3, 0, 0);
    }
    reap(pid);
    // スレッドが持ったまま終わる語。
    struct held *shared = (struct held *)map(0, 4096, 3, 0x21, (word)-1);
    shared_value = (u32)shared;
    // (親へ番号を書く所と 0 にする所を同じにすると、子が走る前に待ち始めても終わりを待てる)
    if (spawn(THREAD_FLAGS, stacks[0] + sizeof stacks[0], (u32 *)&thread_word, &local, (u32 *)&thread_word, holds_lock) < 0) leave(124);
    wait_thread();
    line("died", shared[0].word);
}

static int replaces(void) {
    const char *arguments[] = {"caught", "numbered", 0};
    call3(CALL_EXECVE_THREAD, (word) "/proc/self/exe", (word)arguments, 0);
    return 112;
}

// 長でないスレッドの execve は、他のスレッドを終わらせて、長の番号になる。
static void thread_executed(void) {
    u32 descriptor[4] = {(u32)-1, (u32)&main_local, 0xFFFFF, 0x51};
    if (call3(CALL_SET_THREAD_AREA, (word)descriptor, 0, 0)) leave(121);
    local.entry = descriptor[0];
    local.base = (u32)&thread_local;
    ended_by(replaces);
}

enum { CALL_EVENTFD = 323, CALL_EVENTFD2 = 328, CALL_FCNTL = 221, CALL_FSTAT = 197, CALL_FSYNC = 118, CALL_FTRUNCATE = 93, CALL_IOCTL = 54, CALL_DUP = 41, CALL_FCHMOD = 94, CALL_FCHOWN = 207, CALL_FALLOCATE = 324, CALL_FSTATFS = 100, CALL_FCHDIR = 133, CALL_GETDENTS = 220, CALL_SOCKETCALL = 102 };
enum { COUNTS_DOWN = 1, NO_WAIT = 0x800, CLOSED_ON_EXEC = 0x80000 };

struct piece { const void *at; word len; };

static void outcome(const char *name, sword answer) { line(name, (word)answer); }

static sword take(int fd, word len) {
    u64 value = 0;
    sword read_ = call3(CALL_READ, (word)fd, (word)&value, len);
    if (read_ > 0) line("value high", (word)(value >> 32)), line("value low", (word)value);
    return read_;
}

static sword add(int fd, u64 value, word len) {
    u64 data[2] = {value, 100};
    return call3(CALL_WRITE, (word)fd, (word)data, len);
}

static void polled(const char *name, int fd) {
    struct { int fd; short events, returned; } watched = {fd, 0x23c7, 0};
    outcome(name, call3(SYS_poll, (word)&watched, 1, 0));
    line(name, (word)watched.returned);
}

static void described(int fd) {
    // struct stat64 の mode は 16、nlink は 20、uid は 24、size は 44、blksize は 52 バイト目。
    static u32 status[24];
    outcome("stat", call3(CALL_FSTAT, (word)fd, (word)status, 0));
    line("mode", status[4]);
    line("links", status[5]);
    line("owner", status[6]);
    line("size", status[11]);
    line("block", status[13]);
    if (!readable()) return;
    char path[] = "/proc/self/fd/0";
    path[14] = (char)('0' + fd);
    static char link[64];
    sword length_ = call3(SYS_readlink, (word)path, (word)link, sizeof link);
    outcome("link", length_);
    if (length_ > 0) put(link, (word)length_), text("\n");
    outcome("reopen", call3(CALL_OPEN, (word)path, 0, 0));
}

// 6 番目の引数 (ebp で渡す) を 0 にして呼ぶ。
static sword with_zero_last(word n, word a, word b, word c, word d, word e) {
    sword result;
    __asm__ volatile("push %%ebp\n xor %%ebp, %%ebp\n int $0x80\n pop %%ebp" : "=a"(result) : "0"(n), "b"(a), "c"(b), "d"(c), "S"(d), "D"(e) : "memory");
    return result;
}

static void refusals(int fd) {
    outcome("seek", call3(SYS_lseek, (word)fd, 0, 0));
    outcome("seek far", call3(SYS_lseek, (word)fd, 100, 1));
    outcome("seek nowhere", call3(SYS_lseek, (word)fd, 0, 9));
    outcome("allocate", with_zero_last(CALL_FALLOCATE, (word)fd, 0, 0, 0, 8));
    outcome("owner", call3(CALL_FCHOWN, (word)fd, (word)-1, (word)-1));
    static u32 filesystem[21];
    outcome("filesystem", call3(CALL_FSTATFS, (word)fd, (word)filesystem, 0));
    line("magic", filesystem[0]);
    outcome("enter", call3(CALL_FCHDIR, (word)fd, 0, 0));
    static char entries[64];
    outcome("list", call3(CALL_GETDENTS, (word)fd, (word)entries, sizeof entries));
    word name[3] = {(word)fd, (word)entries, (word)filesystem};
    outcome("socket name", call3(CALL_SOCKETCALL, 6, (word)name, 0));
    u64 value = 1;
    outcome("read at", call5(SYS_pread64, (word)fd, (word)&value, 8, 0, 0));
    outcome("write at", call5(SYS_pwrite64, (word)fd, (word)&value, 8, 0, 0));
    outcome("truncate", call3(CALL_FTRUNCATE, (word)fd, 0, 0));
    outcome("sync", call3(CALL_FSYNC, (word)fd, 0, 0));
    word mapped = map(0, 4096, 1, 1, (word)fd);
    outcome("map", (sword)mapped);
    int queued = -1;
    outcome("queued", call3(CALL_IOCTL, (word)fd, 0x541B, (word)&queued));
    int ends[2];
    if (call3(CALL_PIPE, (word)ends, 0, 0)) leave(130);
    if (call3(CALL_WRITE, (word)ends[1], (word)&value, 8) != 8) leave(131);
    outcome("send from", call4(SYS_sendfile64, (word)ends[1], (word)fd, 0, 8));
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
}

static void vectors(int fd) {
    u64 first = 2, second = 3;
    u32 halves[2] = {0, 0};
    struct piece both[2] = {{&first, 8}, {&second, 8}}, short_after[2] = {{&first, 8}, {&second, 4}}, short_first[2] = {{&first, 4}, {&second, 8}};
    struct piece empty_first[2] = {{&first, 0}, {&second, 8}}, empty_after[2] = {{&first, 8}, {&second, 0}}, nothing[2] = {{&first, 0}, {&second, 0}};
    struct piece split[2] = {{&halves[0], 4}, {&halves[1], 4}};
    outcome("writev", call3(SYS_writev, (word)fd, (word)both, 2));
    outcome("short after", call3(SYS_writev, (word)fd, (word)short_after, 2));
    outcome("short first", call3(SYS_writev, (word)fd, (word)short_first, 2));
    outcome("empty first", call3(SYS_writev, (word)fd, (word)empty_first, 2));
    outcome("empty after", call3(SYS_writev, (word)fd, (word)empty_after, 2));
    outcome("writev nothing", call3(SYS_writev, (word)fd, (word)nothing, 2));
    outcome("readv nothing", call3(SYS_readv, (word)fd, (word)nothing, 2));
    outcome("readv", call3(SYS_readv, (word)fd, (word)split, 2));
    line("first half", halves[0]);
    line("second half", halves[1]);
}

// 空の数の読みと、一杯の数への書きは、他が書くか読むまで待つ。
static void waits(void) {
    int fd = (int)call3(CALL_EVENTFD2, 0, 0, 0);
    sword child = call3(CALL_FORK, 0, 0, 0);
    // (二つのプロセスの書く順は決まらないので、子は書かずに、取り出した数を終わりの値で知らせる)
    if (child == 0) {
        u64 taken = 0;
        sleep_for(100);
        if (add(fd, 9, 8) != 8) leave(1);
        sleep_for(300);
        if (call3(CALL_READ, (word)fd, (word)&taken, 8) != 8) leave(2);
        leave((int)(taken & 0x7f));
    }
    outcome("waited read", take(fd, 8));
    outcome("filled", add(fd, ~0ull - 1, 8));
    outcome("waited write", add(fd, 4, 8));
    reap(child);
    outcome("after", take(fd, 8));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void counters(void) {
    int fd = (int)call3(CALL_EVENTFD2, 5, 0, 0);
    outcome("made", fd);
    outcome("status", call3(CALL_FCNTL, (word)fd, 3, 0));
    outcome("descriptor", call3(CALL_FCNTL, (word)fd, 1, 0));
    described(fd);
    polled("counted", fd);
    outcome("first", take(fd, 8));
    polled("empty", fd);
    outcome("no wait", call3(CALL_FCNTL, (word)fd, 4, NO_WAIT));
    outcome("empty read", take(fd, 8));
    outcome("short write", add(fd, 1, 7));
    outcome("no write", add(fd, 1, 0));
    outcome("short read", take(fd, 4));
    outcome("no read", take(fd, 0));
    outcome("write", add(fd, 3, 8));
    outcome("long write", add(fd, 4, 16));
    outcome("long read", take(fd, 16));
    outcome("most refused", add(fd, ~0ull, 8));
    outcome("most", add(fd, ~0ull - 1, 8));
    outcome("over", add(fd, 1, 8));
    outcome("none over", add(fd, 0, 8));
    polled("full", fd);
    int again = (int)call3(CALL_DUP, (word)fd, 0, 0);
    outcome("shared", take(again, 8));
    outcome("bad write", call3(CALL_WRITE, (word)fd, 1, 8));
    outcome("add", add(fd, 6, 8));
    outcome("bad read", call3(CALL_READ, (word)fd, 1, 8));
    outcome("taken anyway", take(fd, 8));
    vectors(fd);
    refusals(fd);
    outcome("mode", call3(CALL_FCHMOD, (word)fd, 0644, 0));
    call3(CALL_CLOSE, (word)fd, 0, 0);
    call3(CALL_CLOSE, (word)again, 0, 0);
    int ones = (int)call3(CALL_EVENTFD2, 3, COUNTS_DOWN | NO_WAIT | CLOSED_ON_EXEC, 0);
    outcome("status", call3(CALL_FCNTL, (word)ones, 3, 0));
    outcome("descriptor", call3(CALL_FCNTL, (word)ones, 1, 0));
    for (int i = 0; i < 4; i++) outcome("one", take(ones, 8));
    outcome("two", add(ones, 2, 8));
    outcome("one", take(ones, 8));
    call3(CALL_CLOSE, (word)ones, 0, 0);
    outcome("unknown flag", call3(CALL_EVENTFD2, 0, 4, 0));
    int old = (int)call3(CALL_EVENTFD, 7, NO_WAIT, 0);
    outcome("old", call3(CALL_FCNTL, (word)old, 3, 0));
    outcome("old read", take(old, 8));
    call3(CALL_CLOSE, (word)old, 0, 0);
    waits();
}

static void numbered(void) {
    line("leads", own_number() == (u32)call3(CALL_GETPID, 0, 0, 0));
    threads_line("remaining");
}

// `timer_create` のタイマー。時間の長さに依らない事実だけを書く。
enum { CALL_TIMER_CREATE = 259, CALL_TIMER_SETTIME = 260, CALL_TIMER_GETTIME = 261, CALL_TIMER_OVERRUN = 262, CALL_TIMER_DELETE = 263, CALL_TIMER_GETTIME64 = 408, CALL_TIMER_SETTIME64 = 409 };
enum { REAL_CLOCK = 0, STEADY_CLOCK = 1, ABSOLUTE_TIME = 1, TIMED = 14, IGNORE = 1 };
struct event { word value; int number, how, thread; int rest[12]; };
struct spec { sword every_seconds, every_nanos, seconds, nanos; };

static volatile word rang, ring_code, ring_id, ring_overrun, ring_value, ring_asked;

static void on_timer(int signal, struct info *info, struct user_context *user) {
    (void)user;
    rang++;
    ring_code = (word)info->code;
    ring_id = info->first;
    ring_overrun = info->second;
    ring_value = ((word *)info)[5];
    ring_asked = (word)call3(CALL_TIMER_OVERRUN, info->first, 0, 0);
    line("caught", (word)signal);
}

static sword set_timer_to(word id, word flags, struct spec *wanted, struct spec *before) { return call4(CALL_TIMER_SETTIME, id, flags, (word)wanted, (word)before); }

static void told_ring(word expected_id) {
    line("rang", rang);
    line("code", ring_code);
    line("own id", ring_id == expected_id);
    line("value", ring_value);
    line("overrun matches", ring_overrun == ring_asked);
}

static void posix_timers(void) {
    static int ids[3];
    static struct event event;
    static struct spec wanted, got;
    act(TIMED, (word)on_timer, SA_SIGINFO, 0);
    act(SIG_USR, (word)on_timer, SA_SIGINFO, 0);

    line("create", (word)call3(CALL_TIMER_CREATE, REAL_CLOCK, 0, (word)&ids[0]));
    event.value = 1234, event.number = SIG_USR, event.how = 0;
    line("create with event", (word)call3(CALL_TIMER_CREATE, STEADY_CLOCK, (word)&event, (word)&ids[1]));
    event.how = 1;
    line("create quiet", (word)call3(CALL_TIMER_CREATE, STEADY_CLOCK, (word)&event, (word)&ids[2]));
    line("distinct", ids[0] != ids[1] && ids[1] != ids[2]);
    line("bad clock", (word)call3(CALL_TIMER_CREATE, 100, 0, (word)&ids[0]));
    line("raw clock", (word)call3(CALL_TIMER_CREATE, 4, 0, (word)&ids[0]));
    line("bad event", (word)call3(CALL_TIMER_CREATE, REAL_CLOCK, 1, (word)&ids[0]));
    line("bad place", (word)call3(CALL_TIMER_CREATE, REAL_CLOCK, 0, 1));
    event.how = 3;
    line("bad way", (word)call3(CALL_TIMER_CREATE, REAL_CLOCK, (word)&event, (word)&ids[0]) );
    event.how = 0, event.number = 65;
    line("bad signal", (word)call3(CALL_TIMER_CREATE, REAL_CLOCK, (word)&event, (word)&ids[0]));

    // 一度だけ鳴る。
    wanted = (struct spec){0, 0, 0, 20000000};
    line("arm", (word)set_timer_to((word)ids[0], 0, &wanted, &got));
    line("was off", got.seconds == 0 && got.nanos == 0 && got.every_nanos == 0);
    line("read", (word)call3(CALL_TIMER_GETTIME, (word)ids[0], (word)&got, 0));
    line("counting", got.seconds == 0 && got.nanos > 0 && got.nanos <= 20000000 && got.every_nanos == 0);
    sleep_for(100);
    told_ring((word)ids[0]);
    call3(CALL_TIMER_GETTIME, (word)ids[0], (word)&got, 0);
    line("off after", got.seconds == 0 && got.nanos == 0);

    // 過ぎた時刻を頼めば、すぐに鳴る。
    rang = 0;
    wanted = (struct spec){0, 0, 0, 1};
    line("past", (word)set_timer_to((word)ids[1], ABSOLUTE_TIME, &wanted, 0));
    sleep_for(20);
    told_ring((word)ids[1]);

    // 止めている間に何度も過ぎると、一度だけ届いて、過ぎた回数が分かる。
    rang = 0;
    u32 set[2] = {1u << (TIMED - 1), 0};
    call4(SYS_rt_sigprocmask, 0, (word)set, 0, 8);
    wanted = (struct spec){0, 10000000, 0, 10000000};
    set_timer_to((word)ids[0], 0, &wanted, 0);
    sleep_for(100);
    call3(CALL_TIMER_GETTIME, (word)ids[0], (word)&got, 0);
    line("still periodic", got.every_nanos == 10000000 && got.nanos > 0 && got.nanos <= 10000000);
    call4(SYS_rt_sigprocmask, 1, (word)set, 0, 8);
    line("overrun seen", ring_overrun >= 5);
    line("overrun matches", ring_overrun == ring_asked);
    wanted = (struct spec){0, 0, 0, 0};
    set_timer_to((word)ids[0], 0, &wanted, &got);
    line("was periodic", got.every_nanos == 10000000);

    // 残っているシグナルは、掛け直すと捨てる。
    rang = 0;
    call4(SYS_rt_sigprocmask, 0, (word)set, 0, 8);
    wanted = (struct spec){0, 0, 0, 1000000};
    set_timer_to((word)ids[0], 0, &wanted, 0);
    sleep_for(20);
    u32 waiting[2] = {0, 0};
    call3(CALL_SIGPENDING, (word)waiting, 8, 0);
    line("pending", waiting[0]);
    wanted = (struct spec){0, 0, 10, 0};
    set_timer_to((word)ids[0], 0, &wanted, 0);
    call4(SYS_rt_sigprocmask, 1, (word)set, 0, 8);
    line("dropped", rang);

    // 消しても捨てる。
    call4(SYS_rt_sigprocmask, 0, (word)set, 0, 8);
    wanted = (struct spec){0, 0, 0, 1000000};
    set_timer_to((word)ids[0], 0, &wanted, 0);
    sleep_for(20);
    line("delete", (word)call3(CALL_TIMER_DELETE, (word)ids[0], 0, 0));
    call4(SYS_rt_sigprocmask, 1, (word)set, 0, 8);
    line("deleted", rang);
    line("delete again", (word)call3(CALL_TIMER_DELETE, (word)ids[0], 0, 0));
    line("read deleted", (word)call3(CALL_TIMER_GETTIME, (word)ids[0], (word)&got, 0));
    line("set deleted", (word)set_timer_to((word)ids[0], 0, &wanted, 0));
    line("overrun deleted", (word)call3(CALL_TIMER_OVERRUN, (word)ids[0], 0, 0));

    // 何も送らないタイマーは、残りだけを数える。
    wanted = (struct spec){0, 5000000, 0, 5000000};
    set_timer_to((word)ids[2], 0, &wanted, 0);
    sleep_for(30);
    call3(CALL_TIMER_GETTIME, (word)ids[2], (word)&got, 0);
    line("quiet", got.every_nanos == 5000000 && got.nanos > 0 && got.nanos <= 5000000);
    line("quiet rang", rang);
    static struct { long long every_seconds, every_nanos, seconds, nanos; } wide, wide_got;
    wide.seconds = 30;
    line("wide set", (word)call4(CALL_TIMER_SETTIME64, (word)ids[1], 0, (word)&wide, (word)&wide_got));
    line("wide read", (word)call3(CALL_TIMER_GETTIME64, (word)ids[1], (word)&wide_got, 0));
    line("wide left", wide_got.seconds >= 29 && wide_got.seconds <= 30 && wide_got.every_seconds == 0);
    line("no value", (word)set_timer_to((word)ids[1], 0, 0, 0));
    wanted = (struct spec){0, 0, 0, 1000000000};
    line("bad nanos", (word)set_timer_to((word)ids[1], 0, &wanted, 0));

    // 無視している間のシグナルは届かず、受けるようにすれば届く。
    rang = 0;
    call4(SYS_rt_sigaction, TIMED, 0, 0, 8);
    event.how = 0, event.number = TIMED, event.value = 9;
    call3(CALL_TIMER_CREATE, STEADY_CLOCK, (word)&event, (word)&ids[0]);
    static word ignore[8];
    ignore[0] = IGNORE;
    call4(SYS_rt_sigaction, TIMED, (word)ignore, 0, 8);
    wanted = (struct spec){0, 0, 0, 1000000};
    set_timer_to((word)ids[0], 0, &wanted, 0);
    sleep_for(20);
    line("ignored", rang);
    act(TIMED, (word)on_timer, SA_SIGINFO, 0);
    sleep_for(20);
    told_ring((word)ids[0]);

    // 繰り返すタイマーは、受けるようにすれば届く。
    rang = 0;
    call4(SYS_rt_sigaction, TIMED, (word)ignore, 0, 8);
    wanted = (struct spec){10, 0, 0, 1000000};
    set_timer_to((word)ids[0], 0, &wanted, 0);
    sleep_for(20);
    line("ignored", rang);
    act(TIMED, (word)on_timer, SA_SIGINFO, 0);
    sleep_for(50);
    line("periodic after ignore", rang >= 1);
    wanted = (struct spec){0, 0, 0, 0};
    set_timer_to((word)ids[0], 0, &wanted, 0);

    // 写した子には無い。
    sword pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        line("child read", (word)call3(CALL_TIMER_GETTIME, (word)ids[1], (word)&got, 0));
        leave(0);
    }
    finished(pid);

    // 既定の動作は、終わらせる。
    pid = call3(CALL_FORK, 0, 0, 0);
    if (pid == 0) {
        int own;
        call4(SYS_rt_sigaction, TIMED, (word)(word[8]){0}, 0, 8);
        call3(CALL_TIMER_CREATE, REAL_CLOCK, 0, (word)&own);
        wanted = (struct spec){0, 0, 0, 1000000};
        set_timer_to((word)own, 0, &wanted, 0);
        call3(CALL_PAUSE, 0, 0, 0);
        leave(3);
    }
    finished(pid);
}


enum { CALL_READ_LINK = 85, CALL_STATX = 383 };
#include "threaddirs.h"
#include "processone.h"
#include "processfiles.h"
#include "systemlistings.h"
#include "descriptorinfo.h"
#include "lockslisting.h"
#include "archprctl.h"
#include "kernellog.h"
#include "systemtree.h"
#include "ipclimits.h"

int start(word *stack) {
    drop_vdso(stack);
    int count = (int)stack[0];
    char **words = (char **)(stack + 1);
    const char *scene = count > 1 ? words[1] : "";
    if (same(scene, "segmentation")) segmentation();
    else if (same(scene, "arithmetic")) arithmetic();
    else if (same(scene, "state")) state();
    else if (same(scene, "nested")) nested();
    else if (same(scene, "pipe")) pipe();
    else if (same(scene, "overflow")) overflow();
    else if (same(scene, "broken")) broken();
    else if (same(scene, "ended")) ended();
    else if (same(scene, "interrupted")) interrupted();
    else if (same(scene, "held")) held();
    else if (same(scene, "posix")) posix_timers();
    else if (same(scene, "timers")) timers();
    else if (same(scene, "named")) named();
    else if (same(scene, "stopped")) stopped();
    else if (same(scene, "forgotten")) forgotten();
    else if (same(scene, "counted")) counted();
    else if (same(scene, "sent")) sent();
    else if (same(scene, "grouped")) grouped();
    else if (same(scene, "waiter")) waiter();
    else if (same(scene, "replaced")) replaced();
    else if (same(scene, "timers")) timers();
    else if (same(scene, "futex")) futexes();
    else if (same(scene, "futex_signals")) futex_signals();
    else if (same(scene, "robust")) robust();
    else if (same(scene, "robust_executed")) robust_executed();
    else if (same(scene, "threads")) threads();
    else if (same(scene, "process_files")) process_files();
    else if (same(scene, "listings")) system_listings();
    else if (same(scene, "descriptor_info")) descriptor_details();
    else if (same(scene, "lock_listing")) lock_listing();
    else if (same(scene, "arch_prctl")) arch_controls();
    else if (same(scene, "kernel_log")) kernel_log();
    else if (same(scene, "system_tree")) system_tree();
    else if (same(scene, "ipc_limits")) ipc_limits();
    else if (same(scene, "thread_signals")) thread_signals();
    else if (same(scene, "thread_ends")) thread_ends();
    else if (same(scene, "thread_executed")) thread_executed();
    else if (same(scene, "thread_names")) thread_names();
    else if (same(scene, "thread_directories")) thread_directories();
    else if (same(scene, "thread_directories_ended")) thread_directories_ended();
    else if (same(scene, "threads_listed")) threads_listed();
    else if (same(scene, "process_one")) process_one();
    else if (same(scene, "numbered")) numbered();
    else if (same(scene, "counters")) counters();
    else if (same(scene, "selected")) selected();
    else if (same(scene, "selected_signals")) selected_signals();
    else return 2;
    return 0;
}

#else

int start(word *stack) {
    (void)stack;
    return 0;
}

#endif
