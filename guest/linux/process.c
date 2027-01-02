// fork・vfork・wait4・execve の場面を引数の名前で一つ動かし、番号に依らない事実を書く。書く順は wait4 で決める。
#include "linux.h"

#ifdef __aarch64__
enum { CALL_CLONE = 220, CALL_PERSONALITY = 92, CALL_YIELD = 124, CALL_FADVISE = 223, CALL_COPY_RANGE = 285, CALL_EPOLL_CREATE1 = 20, CALL_EPOLL_CTL = 21, CALL_EPOLL_PWAIT = 22, CALL_EVENTFD = 19, CALL_IOCTL = 29, CALL_MMAP = 222, CALL_MPROTECT = 226, CALL_MSYNC = 227, CALL_MADVISE = 233, CALL_MREMAP = 216, CALL_SYMLINKAT = 36, CALL_LINKAT = 37, CALL_SETXATTR = 5, CALL_LSETXATTR = 6, CALL_FSETXATTR = 7, CALL_GETXATTR = 8, CALL_LGETXATTR = 9, CALL_FGETXATTR = 10, CALL_LISTXATTR = 11, CALL_LLISTXATTR = 12, CALL_FLISTXATTR = 13, CALL_REMOVEXATTR = 14, CALL_LREMOVEXATTR = 15, CALL_FREMOVEXATTR = 16, CALL_WAIT4 = 260, CALL_EXECVE = 221, CALL_GETPID = 172, CALL_GETPPID = 173, CALL_PIPE = 59, CALL_FCNTL = 25, CALL_CLOSE = 57, CALL_BRK = 214, CALL_UMASK = 166, CALL_TID_ADDRESS = 96, CALL_PPOLL = 73, CALL_NANOSLEEP = 101, CALL_OPENAT = 56, CALL_LSEEK = 62, CALL_PREAD = 67, CALL_PWRITE = 68, CALL_FTRUNCATE = 46, CALL_SENDFILE = 71, CALL_FSTAT = 80, CALL_READ = 63, CALL_WRITE = 64, CALL_STATX = 291, CALL_GETDENTS = 61, CALL_GETUID = 174, CALL_STATFS = 43, CALL_FSTATFS = 44, CALL_SYSINFO = 179, CALL_UNAME = 160, CALL_CLONE3 = 435, CALL_SIGACTION = 134, CALL_WAITID = 95, CALL_ADJTIMEX = 171, CALL_CLOCK_ADJTIME = 266, CALL_IOPRIO_SET = 30, CALL_IOPRIO_GET = 31, CALL_SETAFFINITY = 122, CALL_GETAFFINITY = 123, CALL_SETATTR = 274, CALL_GETATTR = 275, CALL_SETPRIORITY = 140, CALL_GETPRIORITY = 141, CALL_SETPGID = 154, CALL_FSYNC = 82, CALL_FDATASYNC = 83, CALL_SYNCFS = 267, CALL_FALLOCATE = 47, CALL_FUTEX = 98, CALL_SYSLOG = 116, CALL_MKNODAT = 33, CALL_UNLINKAT = 35, CALL_KILL = 129, CALL_CHDIR = 49, CALL_MKDIRAT = 34, CALL_READLINKAT = 78, CALL_WRITEV = 66, CALL_PRCTL = 167, CALL_SIGPROCMASK = 135, CALL_MUNMAP = 215, CALL_DUP3 = 24, CALL_FCHMODAT = 53, PATH_ONLY = 010000000 };
#elif defined(__x86_64__)
enum { CALL_CLONE = 56, CALL_PERSONALITY = 135, CALL_YIELD = 24, CALL_FADVISE = 221, CALL_COPY_RANGE = 326, CALL_EPOLL_CREATE1 = 291, CALL_EPOLL_CTL = 233, CALL_EPOLL_PWAIT = 281, CALL_EVENTFD = 290, CALL_IOCTL = 16, CALL_MMAP = 9, CALL_MPROTECT = 10, CALL_MSYNC = 26, CALL_MADVISE = 28, CALL_MREMAP = 25, CALL_SYMLINKAT = 266, CALL_LINKAT = 265, CALL_SETXATTR = 188, CALL_LSETXATTR = 189, CALL_FSETXATTR = 190, CALL_GETXATTR = 191, CALL_LGETXATTR = 192, CALL_FGETXATTR = 193, CALL_LISTXATTR = 194, CALL_LLISTXATTR = 195, CALL_FLISTXATTR = 196, CALL_REMOVEXATTR = 197, CALL_LREMOVEXATTR = 198, CALL_FREMOVEXATTR = 199, CALL_WAIT4 = 61, CALL_EXECVE = 59, CALL_GETPID = 39, CALL_GETPPID = 110, CALL_PIPE = 22, CALL_FCNTL = 72, CALL_CLOSE = 3, CALL_BRK = 12, CALL_UMASK = 95, CALL_TID_ADDRESS = 218, CALL_PPOLL = 271, CALL_NANOSLEEP = 35, CALL_OPENAT = 257, CALL_LSEEK = 8, CALL_PREAD = 17, CALL_PWRITE = 18, CALL_FTRUNCATE = 77, CALL_SENDFILE = 40, CALL_FSTAT = 5, CALL_READ = 0, CALL_WRITE = 1, CALL_STATX = 332, CALL_GETDENTS = 217, CALL_GETUID = 102, CALL_STATFS = 137, CALL_FSTATFS = 138, CALL_SYSINFO = 99, CALL_UNAME = 63, CALL_CLONE3 = 435, CALL_SIGACTION = 13, CALL_WAITID = 247, CALL_ADJTIMEX = 159, CALL_CLOCK_ADJTIME = 305, CALL_IOPRIO_SET = 251, CALL_IOPRIO_GET = 252, CALL_SETAFFINITY = 203, CALL_GETAFFINITY = 204, CALL_SETATTR = 314, CALL_GETATTR = 315, CALL_SETPRIORITY = 141, CALL_GETPRIORITY = 140, CALL_SETPGID = 109, CALL_FSYNC = 74, CALL_FDATASYNC = 75, CALL_SYNCFS = 306, CALL_FALLOCATE = 285, CALL_FUTEX = 202, CALL_SYSLOG = 103, CALL_MKNODAT = 259, CALL_UNLINKAT = 263, CALL_KILL = 62, CALL_CHDIR = 80, CALL_MKDIRAT = 258, CALL_READLINKAT = 267, CALL_WRITEV = 20, CALL_PRCTL = 157, CALL_SIGPROCMASK = 14, CALL_MUNMAP = 11, CALL_DUP3 = 292, CALL_FCHMODAT = 268, PATH_ONLY = 010000000, CALL_EPOLL_CREATE = 213, CALL_EPOLL_WAIT = 232, CALL_VFORK = 58 };
#else
enum { CALL_FORK = 2, CALL_CLONE = 120, CALL_WAIT4 = 114, CALL_WAITPID = 7, CALL_EXECVE = 11, CALL_GETPID = 20, CALL_GETPPID = 64, CALL_PIPE = 42, CALL_FCNTL = 55, CALL_CLOSE = 6, CALL_BRK = 45, CALL_UMASK = 60, CALL_TID_ADDRESS = 258, CALL_VFORK = 190, CALL_POLL = 168, CALL_NANOSLEEP = 162, CALL_OPENAT = 295, CALL_LSEEK = 19, CALL_PREAD = 180, CALL_PWRITE = 181, CALL_FTRUNCATE = 93, CALL_SENDFILE = 187, CALL_FSTAT = 197, CALL_READ = 3, CALL_WRITE = 4, CALL_STATX = 383, CALL_GETDENTS = 220, CALL_GETUID = 199, CALL_STATFS = 268, CALL_FSTATFS = 269, CALL_SYSINFO = 116, CALL_UNAME = 122, CALL_CLONE3 = 435, CALL_SIGACTION = 174, CALL_WAITID = 284, CALL_ADJTIMEX = 124, CALL_CLOCK_ADJTIME = 343, CALL_CLOCK_ADJTIME64 = 405, CALL_IOPRIO_SET = 289, CALL_IOPRIO_GET = 290, CALL_SETAFFINITY = 241, CALL_GETAFFINITY = 242, CALL_SETATTR = 351, CALL_GETATTR = 352, CALL_SETPRIORITY = 97, CALL_GETPRIORITY = 96, CALL_SETPGID = 57, CALL_FSYNC = 118, CALL_FDATASYNC = 148, CALL_SYNCFS = 344, CALL_FALLOCATE = 324, CALL_FUTEX = 240, CALL_SYSLOG = 103, CALL_MKNODAT = 297, CALL_UNLINKAT = 301, CALL_KILL = 37, CALL_CHDIR = 12, CALL_MKDIRAT = 296, CALL_READLINKAT = 305, CALL_WRITEV = 146, CALL_PRCTL = 172, CALL_SIGPROCMASK = 175, CALL_MUNMAP = 91, CALL_DUP3 = 330, CALL_PERSONALITY = 136, CALL_YIELD = 158, CALL_FADVISE = 250, CALL_FADVISE_WIDE = 272, CALL_COPY_RANGE = 377, CALL_EPOLL_CREATE1 = 329, CALL_EPOLL_CTL = 255, CALL_EPOLL_PWAIT = 319, CALL_EPOLL_CREATE = 254, CALL_EPOLL_WAIT = 256, CALL_EVENTFD = 328, CALL_IOCTL = 54, CALL_MMAP = 192, CALL_MPROTECT = 125, CALL_MSYNC = 144, CALL_MADVISE = 219, CALL_MREMAP = 163, CALL_SYMLINKAT = 304, CALL_LINKAT = 303, CALL_SETXATTR = 226, CALL_LSETXATTR = 227, CALL_FSETXATTR = 228, CALL_GETXATTR = 229, CALL_LGETXATTR = 230, CALL_FGETXATTR = 231, CALL_LISTXATTR = 232, CALL_LLISTXATTR = 233, CALL_FLISTXATTR = 234, CALL_REMOVEXATTR = 235, CALL_LREMOVEXATTR = 236, CALL_FREMOVEXATTR = 237, CALL_FCHMODAT = 306, PATH_ONLY = 010000000 };
#endif

enum { SIGCHLD = 17, CHILD_CLEARTID = 0x200000, CHILD_SETTID = 0x1000000, PARENT_SETTID = 0x100000, WNOHANG = 1, PAGE = 4096, SAME_MEMORY = 0x100, PARENT_WAITS = 0x4000 };

// ディレクトリだけを開く旗と、最後のリンクをたどらない旗は、CPU によって値が違う。
#ifdef __aarch64__
enum { PATH_DIRECTORY = 040000, PATH_NOFOLLOW = 0100000 };
#elif defined(__x86_64__)
enum { PATH_DIRECTORY = 0200000, PATH_NOFOLLOW = 0400000 };
#else
enum { PATH_DIRECTORY = 0200000, PATH_NOFOLLOW = 0400000 };
#endif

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
        for (volatile u32 i = 0; i < 300000; i++) {}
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

#ifdef __i386__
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

// 親のメモリを使う子のすること。
static enum { LEAVE, EXECUTE, NEST, ADDRESS } doing;
static volatile int tid, address_word;
static volatile char *made;
static char *end_made;
static char **handed;
static u8 stacks[2][4 * PAGE] __attribute__((aligned(16)));
static int depth;

// 子は別のスタックで borrowed_body を呼ぶ。body は戻らない。
static sword borrow(word flags, u8 *top);

__attribute__((used, noreturn)) void borrowed_body(void) {
    value += 10;
    switch (doing) {
    case LEAVE:
        number("child tid", tid == call3(CALL_GETPID, 0, 0, 0));
        made = (volatile char *)map(0, PAGE, 3, 0x22, (word)-1);
        made[0] = 6;
        end_made = (char *)call3(CALL_BRK, 0, 0, 0) + PAGE;
        call3(CALL_BRK, (word)end_made, 0, 0);
        leave(6);
    case EXECUTE: {
        static const char *arguments[] = {"process", "executed", 0};
        call3(CALL_EXECVE, (word)"/proc/self/exe", (word)arguments, (word)handed);
        leave(1);
    }
    case NEST:
        if (depth++ == 0) {
            sword inner = borrow(SIGCHLD | SAME_MEMORY | PARENT_WAITS, stacks[1] + sizeof stacks[1]);
            number("inner value", value);
            reap(inner);
        }
        leave(2);
    case ADDRESS:
        address_word = 8;
        call3(CALL_TID_ADDRESS, (word)&address_word, 0, 0);
        leave(0);
    }
    leave(1);
}

static sword borrow(word flags, u8 *top) {
#ifdef __aarch64__
    register word x8 __asm__("x8") = CALL_CLONE;
    register word x0 __asm__("x0") = flags;
    register word x1 __asm__("x1") = (word)top;
    register word x2 __asm__("x2") = 0;
    register word x3 __asm__("x3") = 0;
    register word x4 __asm__("x4") = (word)&tid;
    __asm__ volatile("svc #0\n cbnz x0, 1f\n bl borrowed_body\n1:" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4) : "memory", "cc", "x30");
    return (sword)x0;
#elif defined(__x86_64__)
    register word r10 __asm__("r10") = (word)&tid;
    register word r8 __asm__("r8") = 0;
    sword result;
    __asm__ volatile("syscall\n test %%rax, %%rax\n jnz 1f\n call borrowed_body\n1:"
                     : "=a"(result)
                     : "0"(CALL_CLONE), "D"(flags), "S"(top), "d"(0), "r"(r10), "r"(r8)
                     : "memory", "cc", "rcx", "r11");
    return result;
#else
    sword result;
    __asm__ volatile("int $0x80\n test %%eax, %%eax\n jnz 1f\n call borrowed_body\n1:"
                     : "=a"(result)
                     : "0"(CALL_CLONE), "b"(flags), "c"(top), "d"(0), "S"(0), "D"(&tid)
                     : "memory", "cc");
    return result;
#endif
}

static void borrowing(int action, word flags) {
    doing = action;
    tid = -1;
    sword pid = borrow(SIGCHLD | SAME_MEMORY | PARENT_WAITS | flags, stacks[0] + sizeof stacks[0]);
    // 子が execve すると、親は子の新しいプログラムと並んで走る。子の出力の後に書くため、先に待つ。
    int status = -1;
    sword got = wait_for(pid, &status, 0);
    number("value", value);
    number("tid", tid == pid ? 1 : tid);
    number("waited", got == pid);
    number("status", status);
}

static void borrowed(char **environment) {
    handed = environment;
    borrowing(LEAVE, CHILD_SETTID | CHILD_CLEARTID);
    number("made", made[0]);
    number("break", call3(CALL_BRK, 0, 0, 0) == (sword)end_made);
    volatile char *more = (char *)map(0, PAGE, 3, 0x22, (word)-1);
    number("apart", more != made);
    borrowing(EXECUTE, CHILD_SETTID | CHILD_CLEARTID);
    borrowing(EXECUTE, PARENT_SETTID);
    borrowing(NEST, 0);
    borrowing(ADDRESS, 0);
    number("address", address_word);
}

// 写しを持つ子でも、CLONE_VFORK の親は子が終わるまで進まない。
static void held(void) {
    volatile int *flag = (int *)map(0, PAGE, 3, 0x21, (word)-1);
    sword pid = call5(CALL_CLONE, SIGCHLD | PARENT_WAITS, 0, 0, 0, 0);
    if (pid == 0) {
        value = 9;
        for (volatile u32 i = 0; i < 2000000; i++) {}
        *flag = 1;
        leave(0);
    }
    number("flag", *flag);
    number("value", value);
    reap(pid);
}

#ifndef __aarch64__
// 子は誰も書かないパイプを読んで残り、始めのプロセスは終わる。
static void left_behind(void) {
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    if (call5(CALL_CLONE, 17, 0, 0, 0, 0) == 0) {
        static char byte;
        call3(CALL_READ, (word)ends[0], (word)&byte, 1);
        text("not reached\n");
        return;
    }
    text("done\n");
}

static void virtual_fork(void) {
    sword pid = call3(CALL_VFORK, 0, 0, 0);
    if (pid == 0) {
        value = 11;
        leave(6);
    }
    number("value", value);
    reap(pid);
}
#endif

// 長さ `len` を、返るまで何度も読み、読めた合計と中身の和を書く。
static void drain(int fd) {
    static u8 room[3000];
    word total = 0, sum = 0;
    sword got;
    while ((got = call3(SYS_read, (word)fd, (word)room, sizeof room)) > 0) {
        for (sword i = 0; i < got; i++) sum += room[i];
        total += (word)got;
    }
    number("total", (sword)total);
    number("sum", (sword)sum);
    number("end", got);
}

static u8 large[200000];

// 一杯になるパイプと空のパイプを、別のプロセスが進むまで待つ。
static void piped(void) {
    for (word i = 0; i < sizeof large; i++) large[i] = (u8)(i % 251);
    int out[2] = {-1, -1}, back[2] = {-1, -1};
    call3(CALL_PIPE, (word)out, 0, 0);
    call3(CALL_PIPE, (word)back, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        call3(CALL_CLOSE, (word)out[1], 0, 0);
        call3(CALL_CLOSE, (word)back[0], 0, 0);
        drain(out[0]);
        call3(SYS_write, (word)back[1], (word)"done", 4);
        leave(0);
    }
    call3(CALL_CLOSE, (word)out[0], 0, 0);
    call3(CALL_CLOSE, (word)back[1], 0, 0);
    number("wrote", call3(SYS_write, (word)out[1], (word)large, sizeof large));
    call3(CALL_CLOSE, (word)out[1], 0, 0);
    char answer[4] = {0};
    number("answer", call3(SYS_read, (word)back[0], (word)answer, sizeof answer));
    put(answer, sizeof answer);
    text("\n");
    number("closed", call3(SYS_read, (word)back[0], (word)answer, sizeof answer));
    reap(pid);
}

// 読む側が無くなるまで書く子は SIGPIPE で終わる。
static void broken(void) {
    int ends[2] = {-1, -1};
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        call3(CALL_CLOSE, (word)ends[0], 0, 0);
        for (;;) call3(SYS_write, (word)ends[1], (word)large, 1000);
    }
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    u8 room[100];
    number("first", call3(SYS_read, (word)ends[0], (word)room, sizeof room));
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    int status = 0;
    wait_for(pid, &status, 0);
    number("signal", status & 0x7F);
}

static void pause_for(long milliseconds) {
    long time[2] = {milliseconds / 1000, milliseconds % 1000 * 1000000};
    call3(CALL_NANOSLEEP, (word)time, 0, 0);
}

#include "sysv.h"
#include "sysv_sem.h"
#include "sysv_shm.h"

// 記述子が読めるようになるのを `milliseconds` まで待つ。答えは起きた記述子の数。
static sword readable(int fd, long milliseconds) {
    struct {
        int fd;
        short events, returned;
    } watched = {fd, 1, 0};
#ifndef __i386__
    long time[2] = {milliseconds / 1000, milliseconds % 1000 * 1000000};
    return call5(CALL_PPOLL, (word)&watched, 1, (word)time, 0, 8);
#else
    return call3(CALL_POLL, (word)&watched, 1, (word)milliseconds);
#endif
}

// 眠っている間に他のプロセスが進み、早く起きるものから書く。
static void sleepers(void) {
    sword slow = fork_process();
    if (slow == 0) {
        pause_for(300);
        text("slow\n");
        leave(1);
    }
    sword quick = fork_process();
    if (quick == 0) {
        pause_for(100);
        text("quick\n");
        leave(2);
    }
    reap(slow);
    reap(quick);
}

// 時間つきの poll は、他のプロセスが書けば時間の前に終わり、書かなければ時間で終わる。
static void timed(void) {
    int ends[2] = {-1, -1};
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        pause_for(100);
        call3(SYS_write, (word)ends[1], (word)"x", 1);
        pause_for(400);
        leave(0);
    }
    number("early", readable(ends[0], 20));
    number("written", readable(ends[0], 5000));
    char byte;
    call3(SYS_read, (word)ends[0], (word)&byte, 1);
    number("silent", readable(ends[0], 20));
    reap(pid);
}

// 子が標準入力を終わりまで読み、親は待つ。
static void fed(void) {
    sword pid = fork_process();
    if (pid == 0) {
        number("arrived", readable(0, 5000));
        drain(0);
        leave(0);
    }
    reap(pid);
}

// 装置の読み書きの答えを書く。
static void device(const char *path, int flags) {
    static u8 room[8192];
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word)path, (word)flags, 0);
    text(path);
    text("\n");
    number("open", fd >= 0 ? 1 : fd);
    if (fd < 0) return;
    for (word i = 0; i < sizeof room; i++) room[i] = 3;
    sword got = call3(SYS_read, (word)fd, (word)room, sizeof room);
    number("read", got);
    // 読んだ所が、元のままか、0 か (乱数はどちらでもない)。
    int kept = 1, zeros = 1;
    for (word i = 0; i < sizeof room; i++) kept &= room[i] == 3, zeros &= room[i] == 0;
    number("kept", kept);
    number("zeros", zeros);
    number("write", call3(SYS_write, (word)fd, (word)room, 100));
    number("bad write", call3(SYS_write, (word)fd, 16, 10));
    number("bad read", call3(SYS_read, (word)fd, 16, 10));
    number("empty write", call3(SYS_write, (word)fd, (word)room, 0));
    number("seek", call3(CALL_LSEEK, (word)fd, 1000, 0));
    number("here", call3(CALL_LSEEK, (word)fd, 0, 1));
    number("pread", call5(CALL_PREAD, (word)fd, (word)room, 10, 5000, 0));
    number("pwrite", call5(CALL_PWRITE, (word)fd, (word)room, 10, 5000, 0));
    number("truncate", call3(CALL_FTRUNCATE, (word)fd, 0, 0));
    number("tty", call3(SYS_ioctl, (word)fd, 0x5401, (word)room));
    number("ready", readable(fd, 0));
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("send from", call4(CALL_SENDFILE, (word)ends[1], (word)fd, 0, 100));
    number("after send", call3(CALL_LSEEK, (word)fd, 0, 1));
    call3(SYS_write, (word)ends[1], (word)"abc", 3);
    int from = (int)call4(CALL_OPENAT, (word)-100, (word)"/proc/self/exe", 0, 0);
    number("send to", call4(CALL_SENDFILE, (word)fd, (word)from, 0, 100));
    call3(CALL_CLOSE, (word)from, 0, 0);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    volatile u8 *mapped = (u8 *)map(0, PAGE, 3, 2, (word)fd);
    number("mapped", (word)mapped > (word)-4096 ? (sword)mapped : mapped[0]);
    struct {
        u64 words[16];
    } status;
    number("stat", call3(CALL_FSTAT, (word)fd, (word)&status, 0));
    const u32 *half = (const u32 *)&status;
#ifdef __aarch64__
    number("mode", half[4]);
    number("links", half[5]);
    number("number", (sword)status.words[4]);
    number("size", (sword)status.words[6]);
#elif defined(__x86_64__)
    number("mode", half[6]);
    number("links", half[4]);
    number("number", (sword)status.words[5]);
    number("size", (sword)status.words[6]);
#else
    number("mode", half[4]);
    number("links", half[5]);
    number("number", half[8]);
    number("size", half[11]);
#endif
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void devices(void) {
    static const char *const paths[] = {"/dev/null", "/dev/zero", "/dev/full", "/dev/random", "/dev/urandom"};
    for (int i = 0; i < 5; i++) device(paths[i], 2);
    int null = (int)call4(CALL_OPENAT, (word)-100, (word)"/dev/null", 0, 0);
    number("read only write", call3(SYS_write, (word)null, (word)"x", 1));
    number("read only shared", (sword)map(0, PAGE, 3, 1, (word)null));
    number("write only read", call3(SYS_read, (word)call4(CALL_OPENAT, (word)-100, (word)"/dev/zero", 1, 0), (word)"x", 1));
    // 子が親と共有する 0 の対応づけ。
    int zero = (int)call4(CALL_OPENAT, (word)-100, (word)"/dev/zero", 2, 0);
    volatile u8 *shared = (u8 *)map(0, PAGE, 3, 1, (word)zero);
    sword pid = fork_process();
    if (pid == 0) {
        shared[0] = 9;
        leave(0);
    }
    reap(pid);
    number("shared", shared[0]);
}

// `/proc/<pid><file>` の名前を `path` に作る。
static void proc_path(char *path, sword pid, const char *file) {
    word used = 0;
    for (const char *head = "/proc/"; *head; head++) path[used++] = *head;
    char digits[24];
    int count = 0;
    word left = (word)pid;
    do digits[count++] = (char)('0' + left % 10); while (left /= 10);
    while (count) path[used++] = digits[--count];
    for (const char *tail = file; *tail; tail++) path[used++] = *tail;
    path[used] = 0;
}

// `/proc/<pid>/cmdline` を開く。
static int cmdline_of(sword pid) {
    char path[40];
    proc_path(path, pid, "/cmdline");
    return (int)call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
}

// `fd` を `piece` バイトずつ読み切り、始めの引数 (実行ファイルの名前) の後を、0 を `|` にして書く。
static void shown(const char *name, int fd, word piece, int skip) {
    char all[256];
    word used = 0;
    sword got;
    number(name, fd >= 0);
    while (used + piece < sizeof all && (got = call3(CALL_READ, (word)fd, (word)(all + used), piece)) > 0) used += (word)got;
    word start = 0;
    if (skip) {
        while (start < used && all[start]) start++;
        number("has name", start < used);
        if (start < used) start++;
    }
    for (word at = start; at < used; at++)
        if (!all[at]) all[at] = '|';
    put(all + start, used - start);
    number("\nend", call3(CALL_READ, (word)fd, (word)all, piece));
}

static void arguments(word count, char **words) {
    int own = cmdline_of(call3(CALL_GETPID, 0, 0, 0));
    number("bad", call3(CALL_READ, (word)own, 16, 8));
    number("nothing", call3(CALL_READ, (word)own, (word)words, 0));
    shown("own", own, 5, 1);
    call3(CALL_CLOSE, (word)own, 0, 0);
    number("write", call4(CALL_OPENAT, (word)-100, (word)"/proc/self/cmdline", 1, 0));
    sword parent = call3(CALL_GETPID, 0, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        shown("parent", cmdline_of(parent), 100, 1);
        // 引数を題に書き換える: 最後の 0 を消し、始めを "T" にする。
        char *last = words[count - 1];
        while (*last) last++;
        *last = 'x';
        words[0][0] = 'T';
        words[0][1] = 0;
        shown("title", cmdline_of(call3(CALL_GETPID, 0, 0, 0)), 100, 0);
        leave(0);
    }
    reap(pid);
    pid = fork_process();
    if (pid == 0) leave(0);
    int ended = cmdline_of(pid);
    pause_for(50);
    shown("ended", ended, 8, 0);
    int reaped = cmdline_of(pid);
    reap(pid);
    char one[8];
    number("reaped", call3(CALL_READ, (word)reaped, (word)one, 8));
}

// `/proc` の列挙の中の番号を順に見て、`own` と `child` があるか、番号が増える順かを書く。
static void listed(sword own, sword child) {
    static _Alignas(8) char entries[1024];
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word)"/proc", 0, 0);
    word found_own = 0, found_child = 0, ascending = 1, last = 0;
    sword got;
    while ((got = call3(CALL_GETDENTS, (word)fd, (word)entries, sizeof entries)) > 0) {
        for (word at = 0; at < (word)got; at += *(unsigned short *)(entries + at + 16)) {
            const char *name = entries + at + 19;
            if (name[0] < '0' || name[0] > '9') continue;
            word value = 0;
            while (*name) value = value * 10 + (word)(*name++ - '0');
            if (value <= last) ascending = 0;
            last = value;
            if (value == (word)own) found_own = 1;
            if (value == (word)child) found_child = 1;
        }
    }
    number("end", got);
    number("own", found_own);
    number("child", found_child);
    number("ascending", ascending);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

// 名前の statx の、番号に依らない欄を書く。
static void described(const char *path, int flags) {
    static _Alignas(8) unsigned char answer[256];
    number("statx", call5(CALL_STATX, (word)-100, (word)path, (word)flags, 0x7ff, (word)answer));
    number("block", *(unsigned *)(answer + 4));
    number("links", *(unsigned *)(answer + 16));
    number("own", *(unsigned *)(answer + 20) == (unsigned)call3(CALL_GETUID, 0, 0, 0));
    number("mode", *(unsigned short *)(answer + 28));
    number("size", *(unsigned *)(answer + 40));
    number("blocks", *(unsigned *)(answer + 48));
}

// `/proc/<pid>/stat` の、名前までと、番号の欄のうち実行の仕方で変わらないものを示す。
static void status(const char *name, int fd) {
    char buffer[1024];
    sword got = call3(CALL_READ, (word)fd, (word)buffer, sizeof buffer - 1);
    if (got <= 0) {
        number(name, got);
        return;
    }
    text(name);
    int close = 0, open = 0;
    while (open < got && buffer[open] != '(') open++;
    for (int i = 0; i < got; i++)
        if (buffer[i] == ')') close = i;
    put(buffer + open, (word)(close + 3 - open));
    // (欄 4 から。番号と、実行の仕方で変わる値は省かずに 0 かどうかだけを示す)
    int field = 4;
    int at = close + 4;
    while (at < got) {
        int end = at;
        while (end < got && buffer[end] != ' ' && buffer[end] != '\n') end++;
        int exact = (field >= 7 && field <= 9) || (field >= 17 && field <= 21) || field == 25 || (field >= 29 && field <= 38) ||
                    (field >= 40 && field <= 44) || field == 52;
        // (失敗の数・始まった時刻・置いたページの数 (Linux は概数)・CPU の番号は、機械で変わる)
        int varying = field == 10 || field == 11 || field == 22 || field == 24 || field == 39;
        text(" ");
        if (varying) text("?");
        else if (exact) put(buffer + at, (word)(end - at));
        else text(end - at == 1 && buffer[at] == '0' ? "0" : "+");
        at = end + 1;
        field++;
    }
    text("\n");
}

// 子の一行を、状態が `state` になるまで読み直してから示す。
static void status_of(const char *name, sword pid, const char *file) {
    char path[32];
    proc_path(path, pid, file);
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
    status(name, fd);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

static void stats(void) {
    status_of("self", call3(CALL_GETPID, 0, 0, 0), "/stat");
    sword pid = fork_process();
    if (pid == 0) {
        pause_for(300);
        leave(3);
    }
    pause_for(100);
    status_of("sleeping", pid, "/stat");
    pause_for(400);
    status_of("ended", pid, "/stat");
    char path[32];
    proc_path(path, call3(CALL_GETPID, 0, 0, 0), "/stat");
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
    // (途中まで読むと、続きは同じ写し)
    char first[4], second[4];
    number("part", call3(CALL_READ, (word)fd, (word)first, 3));
    number("rest", call3(CALL_READ, (word)fd, (word)second, 3));
    number("from the end", call3(CALL_LSEEK, (word)fd, 0, 2));
    number("back", call3(CALL_LSEEK, (word)fd, 0, 0));
    number("again", call3(CALL_READ, (word)fd, (word)second, 3));
    number("same", first[0] == second[0] && first[1] == second[1] && first[2] == second[2]);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    reap(pid);
}

// `struct statfs` (64 ビット) か `struct statfs64` (i386) の、置き場所によらない欄を示す。`whole` なら数も示す。
static void volume_of(const char *name, const char *path, int fd, int whole) {
    static word words[32];
#ifdef __i386__
    sword got = path ? call3(CALL_STATFS, (word)path, 84, (word)words) : call3(CALL_FSTATFS, (word)fd, 84, (word)words);
    // (語の番号: type, bsize, blocks, bfree, bavail, files, ffree, fsid, namelen, frsize, flags)
    static const int counts[] = {2, 3, 4, 5, 6, 7, 8, 9, 10, 11}, tail[] = {14, 15, 16};
#else
    sword got = path ? call3(CALL_STATFS, (word)path, (word)words, 0) : call3(CALL_FSTATFS, (word)fd, (word)words, 0);
    static const int counts[] = {2, 3, 4, 5, 6}, tail[] = {8, 9, 10};
#endif
    number(name, got);
    if (got != 0) return;
    number("type", (sword)words[0]);
    number("bsize", (sword)words[1]);
    for (word i = 0; whole && i < sizeof counts / sizeof *counts; i++) number("count", (sword)words[counts[i]]);
    number("namelen", (sword)words[tail[0]]);
    number("frsize", (sword)words[tail[1]]);
    // (nosuid などは機械の繋ぎ方で変わるので、値が正しい印だけを示す)
    number("flags", (sword)(words[tail[2]] & 0x20));
}

static int contains(const char *text_, word size, const char *wanted) {
    for (word at = 0; at < size; at++) {
        word i = 0;
        while (wanted[i] && at + i < size && text_[at + i] == wanted[i]) i++;
        if (!wanted[i]) return 1;
    }
    return 0;
}

static void volumes(void) {
    volume_of("proc", "/proc", 0, 1);
    volume_of("devices", "/dev", 0, 0);
    volume_of("missing", "/nonexistent", 0, 0);
    volume_of("not a directory", "/proc/mounts/x", 0, 0);
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    volume_of("pipe", 0, ends[0], 1);
    volume_of("closed", 0, 100, 0);
#ifdef __i386__
    number("size", call3(CALL_STATFS, (word) "/proc", 10, (word)ends));
    number("bad", call3(CALL_STATFS, (word) "/proc", 84, 16));
#else
    number("bad", call3(CALL_STATFS, (word) "/proc", 16, 0));
#endif
    static char all[65536];
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word) "/proc/mounts", 0, 0);
    word used = 0;
    sword got;
    while (used < sizeof all && (got = call3(CALL_READ, (word)fd, (word)(all + used), sizeof all - used)) > 0) used += (word)got;
    number("proc is mounted", contains(all, used, " /proc proc "));
    number("from the end", call3(CALL_LSEEK, (word)fd, 0, 2));
}

// sysinfo の、機械に依らない事実。
static void machine(void) {
    static word words[32];
    sword got = call3(CALL_SYSINFO, (word)words, 0, 0);
    number("sysinfo", got);
    number("up", (sword)words[0] > 0);
    number("total", words[4] > 0);
    number("free within total", words[5] <= words[4]);
    number("buffers within total", words[7] <= words[4]);
    number("processes", (words[10] & 0xffff) > 0);
    number("bad", call3(CALL_SYSINFO, 16, 0, 0));
}

// 読んだ内容を `all` に置き、その長さを返す。
static word whole_of(const char *path, char *all, word room) {
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
    number("opened", fd >= 0);
    word used = 0;
    sword got;
    while (used < room && (got = call3(CALL_READ, (word)fd, (word)(all + used), room - used)) > 0) used += (word)got;
    number("from the end", call3(CALL_LSEEK, (word)fd, 0, 2));
    call3(CALL_CLOSE, (word)fd, 0, 0);
    return used;
}

static void reports(void) {
    static char all[65536];
    static const char *const names[] = {"MemTotal:", "MemFree:", "MemAvailable:", "Buffers:", "\nCached:", "SwapCached:", "Active(anon):", "Inactive(file):", "SwapTotal:", "Dirty:", "AnonPages:", "Mapped:", "Shmem:", "Slab:", "SReclaimable:", "PageTables:", "CommitLimit:", "Committed_AS:"};
    word used = whole_of("/proc/meminfo", all, sizeof all);
    for (word i = 0; i < sizeof names / sizeof *names; i++) number(names[i], contains(all, used, names[i]));
    number("starts with the total", contains(all, 9, "MemTotal:"));
    word line = 0;
    while (line < used && all[line] != '\n') line++;
    // (一行目の長さは、主記憶の大きさによらない)
    number("width", (sword)line);
    used = whole_of("/proc/uptime", all, sizeof all);
    number("two decimals", used > 8 && all[used - 4] == '.');
    used = whole_of("/proc/loadavg", all, sizeof all);
    number("averages", used > 10 && all[1] == '.' && contains(all, used, "/"));
    used = whole_of("/proc/cpuinfo", all, sizeof all);
    number("processors", contains(all, used, "processor\t: 0\n"));
    number("ends with a blank line", used > 2 && all[used - 1] == '\n' && all[used - 2] == '\n');
    static const char *const sent[] = {"/proc/cpuinfo", "/proc/meminfo", "/proc/uptime", "/proc/loadavg", "/proc/mounts", "/proc/self/stat", "/proc/self/cmdline"};
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    for (word i = 0; i < sizeof sent / sizeof *sent; i++) {
        int fd = (int)call4(CALL_OPENAT, (word)-100, (word)sent[i], 0, 0);
        sword got = call4(CALL_SENDFILE, (word)ends[1], (word)fd, 0, 64);
        number("sent", got > 0 ? 1 : got);
        if (got > 0) call3(CALL_READ, (word)ends[0], (word)all, sizeof all);
        call3(CALL_CLOSE, (word)fd, 0, 0);
    }
    described("/proc/meminfo", 0);
    described("/proc/uptime", 0);
    described("/proc/loadavg", 0);
    described("/proc/cpuinfo", 0);
}

// fsync・fdatasync・syncfs を、種類の違うものの記述子で。
static void flushes(void) {
    static const char *const paths[] = {"/dev", "/dev/null", "/proc", "/proc/meminfo", "."};
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword fds[8];
    word count = 0;
    for (word i = 0; i < sizeof paths / sizeof *paths; i++) fds[count++] = call4(CALL_OPENAT, (word)-100, (word)paths[i], 0, 0);
    fds[count++] = ends[0];
    fds[count++] = ends[1];
    fds[count++] = 100;
    for (word i = 0; i < count; i++) {
        number("opened", fds[i] >= 0);
        number("fsync", call3(CALL_FSYNC, (word)fds[i], 0, 0));
        number("fdatasync", call3(CALL_FDATASYNC, (word)fds[i], 0, 0));
        // "." (4 番目) は本物ではディスクの上にある。そこの syncfs は、CI ではビルドの出力を全部書き出すまで 20 秒以上返らない。
        if (i != 4) number("syncfs", call3(CALL_SYNCFS, (word)fds[i], 0, 0));
    }
}

// 持ち主とグループを変える呼び出しの答えを並べる。
static void owners(void) {
#ifdef __i386__
    word own = (word)call3(CALL_GETUID, 0, 0, 0), group = (word)call3(200, 0, 0, 0);
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word) "owned", 0101, 04755);
    number("made", fd >= 0);
    call3(94, (word)fd, 06755, 0);
    number("keep", call3(212, (word) "owned", (word)-1, (word)-1));
    described("owned", 0);
    call3(94, (word)fd, 06745, 0);
    number("self", call3(212, (word) "owned", own, group));
    described("owned", 0);
    number("other user", call3(212, (word) "owned", own + 1, (word)-1));
    number("other group", call3(212, (word) "owned", (word)-1, group + 7));
    number("descriptor", call3(207, (word)fd, own, (word)-1));
    number("short", call3(182, (word) "owned", 0xffff, group));
    number("short descriptor", call3(95, (word)fd, own, 0xffff));
    number("link", call3(198, (word) "owned", (word)-1, (word)-1));
    number("at", call5(298, (word)-100, (word) "owned", (word)-1, group, 0));
    number("empty", call5(298, (word)fd, (word) "", (word)-1, (word)-1, 0x1000));
    number("flags", call5(298, (word)-100, (word) "owned", (word)-1, (word)-1, 1));
    number("missing", call3(212, (word) "nowhere", (word)-1, (word)-1));
    number("system", call3(212, (word) "/", own, (word)-1));
    number("closed", call3(207, 100, (word)-1, (word)-1));
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("pipe", call3(207, (word)ends[0], own, group));
    number("pipe other", call3(207, (word)ends[0], own + 1, (word)-1));
    call3(10, (word) "owned", 0, 0);
#else
    number("closed", call5(54, 100, (word) "x", (word)-1, (word)-1, 0));
    number("open closed", call3(55, 100, (word)-1, (word)-1));
#endif
}

// Arm64 が `PER_LINUX32` を受け付けるかは CPU が 32 ビットのプログラムを動かせるかで決まるので、Arm64 では置かない。
#ifdef __aarch64__
enum { OTHER_PERSONA = 0, CHILD_PERSONA = 0 };
#elif defined(__x86_64__)
enum { OTHER_PERSONA = 0x40008, CHILD_PERSONA = 8 };
#else
enum { OTHER_PERSONA = 0x40008, CHILD_PERSONA = 8 };
#endif

// nice 値と、動ける CPU の集まり。
// 始めの旗は起こし方で違うので、置いた後の値だけを出す。
static void personas(void) {
    call3(CALL_PERSONALITY, 0x40000, 0, 0);
    number("set", call3(CALL_PERSONALITY, OTHER_PERSONA, 0, 0));
    number("asked", call3(CALL_PERSONALITY, -1, 0, 0));
    number("changed", call3(CALL_PERSONALITY, 0x40000, 0, 0));
    number("back", call3(CALL_PERSONALITY, OTHER_PERSONA, 0, 0));
    sword child = call5(CALL_CLONE, 17, 0, 0, 0, 0);
    if (child == 0) {
        number("child", call3(CALL_PERSONALITY, CHILD_PERSONA, 0, 0));
        leave(0);
    }
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
    number("kept", call3(CALL_PERSONALITY, -1, 0, 0));
}

static void io_priority(const char *name, sword which, sword who) { number(name, call3(CALL_IOPRIO_GET, which, who, 0)); }

// 写した子が見る自分の値。
static void io_priority_of_child(void) {
    sword child = call5(CALL_CLONE, 17, 0, 0, 0, 0);
    if (child == 0) {
        io_priority("child", 1, 0);
        leave(0);
    }
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
}

static void io_priorities(void) {
    number("group", call3(CALL_SETPGID, 0, 0, 0));
    io_priority("own", 1, 0);
    io_priority("own group", 2, 0);
    io_priority("init", 1, 1);
    io_priority("parent", 1, call3(CALL_GETPPID, 0, 0, 0));
    io_priority("kind 0", 0, 0);
    io_priority("kind 4", 4, 0);
    io_priority("missing", 1, 99999999);
    io_priority("missing group", 2, 99999999);
    io_priority("missing user", 3, 123456);
    static const word values[] = {0, 1, 8, 0x2000, 0x4000, 0x4004, 0x4008, 0x5fff, 0x6007, 0x8000, 0xe000, 0x14000, 0xffffffff};
    for (word i = 0; i < sizeof values / sizeof *values; i++) {
        number("set", call3(CALL_IOPRIO_SET, 1, 0, values[i]));
        io_priority("own", 1, 0);
        io_priority("own group", 2, 0);
        io_priority_of_child();
    }
    number("bad kind first", call3(CALL_IOPRIO_SET, 0, 0, 0x8000));
    number("unprivileged first", call3(CALL_IOPRIO_SET, 0, 0, 0x2000));
    number("set kind 0", call3(CALL_IOPRIO_SET, 0, 0, 0x4000));
    number("set kind 4", call3(CALL_IOPRIO_SET, 4, 0, 0x4000));
    number("set missing", call3(CALL_IOPRIO_SET, 1, 99999999, 0x4000));
    number("set init", call3(CALL_IOPRIO_SET, 1, 1, 0x4000));
    number("set group", call3(CALL_IOPRIO_SET, 2, 0, 0x6000));
    io_priority("own", 1, 0);
    number("reset", call3(CALL_IOPRIO_SET, 1, 0, 0));
    number("nicer", call3(CALL_SETPRIORITY, 0, 0, 10));
    io_priority("own", 1, 0);
    io_priority("own group", 2, 0);
}

// 時計の調整の構造体。`wide` は 64 ビットの欄の形。
static u32 adjustment[52];

// 時刻合わせの様子は機械ごとに違うので、成功ならどの機械でも同じ欄だけを出す。
static void adjusted(sword result, int wide) {
    number("result", result < 0 ? result : 0);
    if (result < 0) return;
    number("modes", adjustment[0]);
    number("precision", adjustment[wide ? 14 : 7]);
    number("tolerance", adjustment[wide ? 16 : 8]);
    number("pulses", adjustment[wide ? 24 : 12]);
    number("padding", wide ? adjustment[11] == 0xabababab : adjustment[21] == 0);
    number("reserved", adjustment[wide ? 51 : 31] == (wide ? 0xabababab : 0));
}

static u32 *to_adjust(u32 modes) {
    for (word i = 0; i < 52; i++) adjustment[i] = 0xabababab;
    adjustment[0] = modes;
    return adjustment;
}

// `call` は adjtimex なら時計の番号を取らない。
static void adjusting(word call, int wide) {
    static const u32 modes[] = {0, 1, 0x8000, 0x8001, 0xa001, 0xa101, 0x4000, 0x100, 0x2000, 0x80};
    for (word i = 0; i < sizeof modes / sizeof *modes; i++) {
        u32 *record = to_adjust(modes[i]);
        adjusted(call == CALL_ADJTIMEX ? call3(call, (word)record, 0, 0) : call3(call, 0, (word)record, 0), wide);
    }
    number("nowhere", call == CALL_ADJTIMEX ? call3(call, 1, 0, 0) : call3(call, 10, 1, 0));
    if (call == CALL_ADJTIMEX) return;
    static const sword clocks[] = {-1, 1, 4, 10, 11, 12, 99};
    for (word i = 0; i < sizeof clocks / sizeof *clocks; i++) number("clock", call3(call, clocks[i], (word)to_adjust(0), 0));
}

static void clock_adjustments(void) {
    int wide = sizeof(word) == 8;
    adjusting(CALL_ADJTIMEX, wide);
    adjusting(CALL_CLOCK_ADJTIME, wide);
#ifdef __i386__
    adjusting(CALL_CLOCK_ADJTIME64, 1);
#endif
}

static void priorities(void) {
    // 番号 1 は root のもの。読むのは誰でもでき、変えるのは断られる。
    static unsigned char whole[128];
    number("init", call3(CALL_GETPRIORITY, 0, 1, 0));
    number("init lower", call3(CALL_SETPRIORITY, 0, 1, 5));
    number("init raise", call3(CALL_SETPRIORITY, 0, 1, -5));
    number("init affinity", call3(CALL_GETAFFINITY, 1, 8, (word)whole));
    number("init set affinity", call3(CALL_SETAFFINITY, 1, 8, (word)whole));
    number("parent", call3(CALL_GETPRIORITY, 0, call3(CALL_GETPPID, 0, 0, 0), 0));
    // (試験を動かすプロセスを含まないグループにする)
    number("group", call3(CALL_SETPGID, 0, 0, 0));
    number("process", call3(CALL_GETPRIORITY, 0, 0, 0));
    number("own group", call3(CALL_GETPRIORITY, 1, 0, 0));
    number("bad which", call3(CALL_GETPRIORITY, 3, 0, 0));
    number("bad which set", call3(CALL_SETPRIORITY, 3, 0, 0));
    number("missing", call3(CALL_GETPRIORITY, 0, 99999999, 0));
    number("missing set", call3(CALL_SETPRIORITY, 0, 99999999, 0));
    number("missing user", call3(CALL_SETPRIORITY, 2, 123456, 0));
    number("lower", call3(CALL_SETPRIORITY, 0, 0, 5));
    number("lowered", call3(CALL_GETPRIORITY, 0, 0, 0));
    number("raise", call3(CALL_SETPRIORITY, 0, 0, 0));
    number("group lower", call3(CALL_SETPRIORITY, 1, 0, 100));
    number("group lowered", call3(CALL_GETPRIORITY, 1, 0, 0));
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword child = call5(CALL_CLONE, 17, 0, 0, 0, 0);
    if (child == 0) {
        number("child", call3(CALL_GETPRIORITY, 0, 0, 0));
        leave(0);
    }
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
    // (/proc/self/stat の 18 番目と 19 番目)
    static char line[512];
    sword fd = call4(CALL_OPENAT, (word)-100, (word) "/proc/self/stat", 0, 0);
    sword length = call3(CALL_READ, (word)fd, (word)line, sizeof line);
    sword start = 0, spaces = 0;
    while (start < length && spaces < 17) spaces += line[start++] == ' ';
    sword end = start, fields = 0;
    while (end < length && fields < 2) fields += line[end++] == ' ';
    put(line + start, (word)(end - start));
    put("\n", 1);
    static unsigned char mask[128];
    static const word lengths[] = {0, 3, 4, 8};
    for (word i = 0; i < sizeof lengths / sizeof *lengths; i++) number("affinity", call3(CALL_GETAFFINITY, 0, lengths[i], (word)mask));
    // (8 より長いと、カーネルの CPU の数の上限で答えが変わる)
    number("long affinity", call3(CALL_GETAFFINITY, 0, sizeof mask, (word)mask) >= 8);
    number("affinity of nobody", call3(CALL_GETAFFINITY, 99999999, sizeof mask, (word)mask));
    number("affinity nowhere", call3(CALL_GETAFFINITY, 0, sizeof mask, 1));
    number("own affinity", call3(CALL_GETAFFINITY, 0, 8, (word)mask));
    number("set own", call3(CALL_SETAFFINITY, 0, sizeof mask, (word)mask));
    number("set nobody", call3(CALL_SETAFFINITY, 99999999, sizeof mask, (word)mask));
    number("set nowhere", call3(CALL_SETAFFINITY, 0, sizeof mask, 1));
    static unsigned char empty[128];
    number("set empty", call3(CALL_SETAFFINITY, 0, sizeof empty, (word)empty));
    number("set short", call3(CALL_SETAFFINITY, 0, 0, (word)empty));
}

// struct sched_attr。
struct schedule_record { unsigned int size, policy; unsigned long long flags; int nice; unsigned int priority; unsigned long long runtime, deadline, period; unsigned int least, most, beyond; };

static struct schedule_record schedule;

// 読んだ欄のうち、カーネルの版で変わらないもの。
static void schedule_read(sword who, word length) {
    schedule = (struct schedule_record){.size = 1, .policy = 2, .nice = 3, .priority = 4, .beyond = 7};
    number("get", call4(CALL_GETATTR, who, (word)&schedule, length, 0));
    number("size", schedule.size);
    number("policy", schedule.policy);
    number("flags", (word)schedule.flags);
    number("nice", schedule.nice);
    number("priority", schedule.priority);
}

static void schedule_write(const char *name, sword who, unsigned int size, unsigned int policy, int nice, unsigned int priority) {
    schedule = (struct schedule_record){.size = size, .policy = policy, .nice = nice, .priority = priority};
    number(name, call3(CALL_SETATTR, who, (word)&schedule, 0));
    number("size left", schedule.size);
}

static void schedules(void) {
    schedule_read(0, 56);
    schedule_read(0, 48);
    schedule_read(0, 100);
    schedule_read(1, 56);
    schedule_read(99999999, 56);
    number("short", call4(CALL_GETATTR, 0, (word)&schedule, 47, 0));
    number("long", call4(CALL_GETATTR, 0, (word)&schedule, 4097, 0));
    number("negative", call4(CALL_GETATTR, (word)-1, (word)&schedule, 56, 0));
    number("flag", call4(CALL_GETATTR, 0, (word)&schedule, 56, 1));
    number("nowhere", call4(CALL_GETATTR, 0, 1, 56, 0));
    number("zero", call4(CALL_GETATTR, 0, 0, 56, 0));
    schedule_write("nicer", 0, 56, 0, 4, 0);
    schedule_read(0, 56);
    schedule_write("back", 0, 56, 0, 0, 0);
    schedule_write("unsized", 0, 0, 0, 100, 0);
    schedule_read(0, 56);
    schedule_write("too small", 0, 47, 0, 19, 0);
    schedule_write("too large", 0, 4097, 0, 19, 0);
    schedule_write("negative policy", 0, 56, 0x80000000, 19, 0);
    schedule_write("unknown policy", 0, 56, 4, 19, 0);
    schedule_write("normal with priority", 0, 56, 0, 19, 1);
    schedule_write("fifo without priority", 0, 56, 1, 19, 0);
    schedule_write("init", 1, 56, 0, 19, 0);
    schedule_write("missing", 99999999, 56, 0, 19, 0);
    static struct { struct schedule_record record; unsigned int tail[2]; } longer;
    longer.record = (struct schedule_record){.size = 64, .nice = 19};
    number("zero tail", call3(CALL_SETATTR, 0, (word)&longer, 0));
    longer.tail[1] = 1;
    number("set tail", call3(CALL_SETATTR, 0, (word)&longer, 0));
    number("size left", longer.record.size);
    number("set nowhere", call3(CALL_SETATTR, 0, 1, 0));
    number("set zero", call3(CALL_SETATTR, 0, 0, 0));
    number("set flag", call3(CALL_SETATTR, 0, (word)&schedule, 1));
    schedule_read(0, 56);
}

// clone3 の引数 (struct clone_args)。どの欄も 64 ビット。
struct clone_record { unsigned long long flags, pidfd, child_tid, parent_tid, exit_signal, stack, stack_size, tls, set_tid, set_tid_size, cgroup, later; };

static sword clone_with(struct clone_record *record, word size) { return call3(CALL_CLONE3, (word)record, size, 0); }

// シグナル `signal` の今の動作 (関数の欄)。
static word handler_of(word signal) {
    static word action[8];
    call4(CALL_SIGACTION, signal, 0, (word)action, 8);
    return action[0];
}

static void clones(void) {
    static struct clone_record record;
    number("small", clone_with(&record, 63));
    number("large", clone_with(&record, 4097));
    number("nowhere", call3(CALL_CLONE3, 1, 64, 0));
    record.exit_signal = 65;
    number("signal", clone_with(&record, 64));
    record.exit_signal = SIGCHLD;
    record.flags = 0x400000;
    number("detached", clone_with(&record, 64));
    record.flags = 0;
    record.stack = 4096;
    number("stack without size", clone_with(&record, 64));
    record.stack = 0;
    record.flags = 0x800;
    number("handlers without memory", clone_with(&record, 64));
    record.flags = 0;
    record.later = 1;
    number("unknown field", clone_with(&record, sizeof record));
    record.later = 0;
    // 関数 (呼ばない) と無視の動作を置いて、子の動作を見る。
    static word action[8];
    action[0] = 4096;
    call4(CALL_SIGACTION, 10, (word)action, 0, 8);
    action[0] = 1;
    call4(CALL_SIGACTION, 12, (word)action, 0, 8);
    static int in_parent;
    static const unsigned long long flags[] = {0, 0x100000000ULL};
    for (word i = 0; i < sizeof flags / sizeof *flags; i++) {
        record.flags = flags[i] | PARENT_SETTID;
        record.parent_tid = (word)&in_parent;
        sword child = clone_with(&record, sizeof record);
        if (child == 0) {
            number("caught", (sword)handler_of(10));
            number("ignored", (sword)handler_of(12));
            leave(3);
        }
        // (子の書いた行の後に書く。子が終わるのを待てば、順は決まる)
        reap(child);
        number("told", in_parent == child);
    }
}

// waitid の答えと、書かれた siginfo の欄。
static void waited(const char *name, word kind, sword id, word options) {
    static int information[32];
    for (word i = 0; i < 32; i++) information[i] = 0x55555555;
    number(name, call5(CALL_WAITID, kind, (word)id, (word)information, options, 0));
    word shift = sizeof(word) == 8 ? 1 : 0;
    number("signal", information[0]);
    number("code", information[2]);
    number("pid", information[3 + shift] > 0);
    number("status", information[5 + shift]);
}

static void waits(void) {
    waited("no options", 0, 0, 0);
    waited("bad kind", 9, 0, 4);
    waited("bad pid", 1, 0, 4);
    waited("bad group", 2, -1, 4);
    waited("no child", 0, 0, 4);
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        char byte;
        call3(CALL_READ, (word)ends[0], (word)&byte, 1);
        leave(9);
    }
    waited("running", 0, 0, 5);
    waited("stopped only", 0, 0, 3);
    call3(SYS_write, (word)ends[1], (word) "x", 1);
    waited("kept", 1, child, 0x1000004);
    waited("stopped of ended", 1, child, 2);
    waited("taken", 2, 0, 4);
    waited("gone", 1, child, 4);
    number("nowhere", call5(CALL_WAITID, 0, 0, 1, 4, 0));
    number("no information", call5(CALL_WAITID, 0, 0, 0, 4, 0));
}

static sword make_node(const char *path, word mode, word device) { return call4(CALL_MKNODAT, (word)-100, (word)path, mode, device); }
static sword open_path(const char *path, word flags) { return call4(CALL_OPENAT, (word)-100, (word)path, flags, 0); }
static sword unlink_path(const char *path) { return call3(CALL_UNLINKAT, (word)-100, (word)path, 0); }

// 記述子の起きたことを、待たずに見る。
static sword events(int fd) {
    struct {
        int fd;
        short events, returned;
    } watched = {fd, 5, 0};
#ifndef __i386__
    long time[2] = {0, 0};
    call5(CALL_PPOLL, (word)&watched, 1, (word)time, 0, 8);
#else
    call3(CALL_POLL, (word)&watched, 1, 0);
#endif
    return watched.returned;
}

// 名前つきパイプを作り、開き、読み書きする。
static void fifos(void) {
    enum { READ = 0, WRITE = 1, BOTH = 2, NONBLOCK = 0x800, FIONREAD = 0x541B };
    call3(CALL_UMASK, 022, 0, 0);
    number("made", make_node("fifo", 0010666, 0));
    number("again", make_node("fifo", 0010666, 0));
    number("file", make_node("plain", 0100640, 0));
    number("untyped", make_node("untyped", 0600, 0));
    number("file again", make_node("plain", 0010600, 0));
    number("directory", make_node("directory", 0040700, 0));
    number("bad kind", make_node("bad", 0170000, 0));
    number("device", make_node("device", 0020600, 0x103));
    number("block device", make_node("device", 0060600, 0x800));
    number("device over file", make_node("plain", 0020600, 0x103));
    number("no parent", make_node("nowhere/fifo", 0010600, 0));
    number("slash", make_node("slashed/", 0010600, 0));
    described("fifo", 0);
    described("plain", 0);
    described("untyped", 0);
    number("directory open", open_path("fifo", PATH_DIRECTORY));
    number("without reader", open_path("fifo", WRITE | NONBLOCK));
    int in = (int)open_path("fifo", READ | NONBLOCK);
    number("reader", in >= 0);
    char buffer[8];
    number("no writer", call3(SYS_read, (word)in, (word)buffer, sizeof buffer));
    number("never written", events(in));
    int out = (int)open_path("fifo", WRITE | NONBLOCK);
    number("writer", out >= 0);
    number("empty", call3(SYS_read, (word)in, (word)buffer, sizeof buffer));
    number("write", call3(SYS_write, (word)out, (word) "hi", 2));
    int waiting = 0;
    number("asked", call3(SYS_ioctl, (word)in, FIONREAD, (word)&waiting));
    number("waiting", waiting);
    number("readable", events(in));
    number("writable", events(out));
    number("seek", call3(CALL_LSEEK, (word)in, 0, 1));
    number("truncate", call3(CALL_FTRUNCATE, (word)out, 0, 0));
    number("sync", call3(CALL_FSYNC, (word)out, 0, 0));
    number("pipe size", call3(CALL_FCNTL, (word)in, 1032, 0));
    number("read", call3(SYS_read, (word)in, (word)buffer, sizeof buffer));
    number("read from writer", call3(SYS_read, (word)out, (word)buffer, sizeof buffer));
    number("write to reader", call3(SYS_write, (word)in, (word) "x", 1));
    call3(CALL_CLOSE, (word)out, 0, 0);
    number("hung up", events(in));
    number("ended", call3(SYS_read, (word)in, (word)buffer, sizeof buffer));
    call3(CALL_CLOSE, (word)in, 0, 0);
    int both = (int)open_path("fifo", BOTH);
    number("both", both >= 0);
    number("both write", call3(SYS_write, (word)both, (word) "abc", 3));
    number("both read", call3(SYS_read, (word)both, (word)buffer, sizeof buffer));
    number("both events", events(both));
    number("kept", call3(SYS_write, (word)both, (word) "left", 4));
    call3(CALL_CLOSE, (word)both, 0, 0);
    // (開いたものが無くなれば、内容は捨てる)
    both = (int)open_path("fifo", BOTH | NONBLOCK);
    number("discarded", call3(SYS_read, (word)both, (word)buffer, sizeof buffer));
    call3(CALL_CLOSE, (word)both, 0, 0);
    // 書く側が後から開く。読む側の open は、それまで待つ。
    sword child = fork_process();
    if (child == 0) {
        pause_for(100);
        int fd = (int)open_path("fifo", WRITE);
        // (開き終えた二つのどちらが先に進むかは決まらないので、読む側が書いた後に書く)
        pause_for(100);
        number("child opened", fd >= 0);
        call3(SYS_write, (word)fd, (word) "data", 4);
        pause_for(100);
        leave(0);
    }
    in = (int)open_path("fifo", READ);
    number("opened", in >= 0);
    number("got", call3(SYS_read, (word)in, (word)buffer, sizeof buffer));
    number("end", call3(SYS_read, (word)in, (word)buffer, sizeof buffer));
    call3(CALL_CLOSE, (word)in, 0, 0);
    reap(child);
    // 読む側が後から開く。
    child = fork_process();
    if (child == 0) {
        pause_for(100);
        int fd = (int)open_path("fifo", READ);
        sword got = call3(SYS_read, (word)fd, (word)buffer, sizeof buffer);
        // (書いた側とどちらが先に進むかは決まらないので、書く側が書き終えた後に書く)
        pause_for(100);
        number("child got", got);
        leave(0);
    }
    out = (int)open_path("fifo", WRITE);
    number("opened", out >= 0);
    number("sent", call3(SYS_write, (word)out, (word) "back", 4));
    reap(child);
    call3(CALL_CLOSE, (word)out, 0, 0);
    // 読む側が居なくなった後に書くと SIGPIPE。
    child = fork_process();
    if (child == 0) {
        int fd = (int)open_path("fifo", BOTH);
        int write_only = (int)open_path("fifo", WRITE);
        call3(CALL_CLOSE, (word)fd, 0, 0);
        call3(SYS_write, (word)write_only, (word) "x", 1);
        leave(1);
    }
    reap(child);
    // 相手を待つ間に、シグナルで終わる。
    child = fork_process();
    if (child == 0) {
        open_path("fifo", READ);
        leave(1);
    }
    pause_for(100);
    number("kill", call3(CALL_KILL, (word)child, 15, 0));
    reap(child);
    number("no reader left", open_path("fifo", WRITE | NONBLOCK));
    number("removed", unlink_path("fifo"));
    number("removed file", unlink_path("plain"));
    number("removed untyped", unlink_path("untyped"));
}

// `/proc/<pid>/stat` の状態の一字。
static sword state_of(sword pid) {
    static char path[64], buffer[512];
    proc_path(path, pid, "/stat");
    int fd = (int)open_path(path, 0);
    sword got = call3(CALL_READ, (word)fd, (word)buffer, sizeof buffer);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    for (sword at = got - 2; at > 0; at--)
        if (buffer[at - 2] == ')') return buffer[at];
    return 0;
}

// `wait4` の答えが子かと、様子の語を書く。
static void changed(const char *name, sword child, word options) {
    int status = -1;
    sword got = wait_for(child, &status, (int)options);
    number(name, got == child ? status : got);
}

// 子を一つ、パイプから一バイト読んで、その値で終わるように作る。
static sword reader(int *write_end) {
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        char byte = 0;
        call3(CALL_CLOSE, (word)ends[1], 0, 0);
        call3(SYS_read, (word)ends[0], (word)&byte, 1);
        // (続いた子が、親の続いた知らせを受け取る前に終わらないようにする)
        pause_for(100);
        leave(byte);
    }
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    *write_end = ends[1];
    return child;
}

// ジョブ制御で止めて続ける。
static void stops(void) {
    enum { NOHANG = 1, UNTRACED = 2, FOLLOWED = 8, KILL = 9, TERM = 15, CONT = 18, STOP = 19, TSTP = 20 };
    int out;
    sword child = reader(&out);
    pause_for(100);
    number("kill", call3(CALL_KILL, (word)child, STOP, 0));
    changed("stopped", child, UNTRACED);
    changed("told once", child, UNTRACED | NOHANG);
    call3(SYS_write, (word)out, (word) "A", 1);
    pause_for(100);
    changed("still stopped", child, NOHANG);
    number("state", state_of(child));
    call3(CALL_KILL, (word)child, CONT, 0);
    changed("continued", child, FOLLOWED);
    changed("ended", child, 0);
    call3(CALL_CLOSE, (word)out, 0, 0);
    child = reader(&out);
    call3(CALL_KILL, (word)child, STOP, 0);
    waited("stop kept", 1, child, 2 | 0x1000000);
    waited("stop", 1, child, 2);
    waited("stop gone", 1, child, 2 | NOHANG);
    call3(CALL_KILL, (word)child, CONT, 0);
    waited("continue", 1, child, FOLLOWED);
    // 止まっている間のシグナルは、続いてから届く。
    call3(CALL_KILL, (word)child, STOP, 0);
    changed("stopped", child, UNTRACED);
    call3(CALL_KILL, (word)child, TERM, 0);
    pause_for(100);
    changed("not yet", child, NOHANG);
    call3(CALL_KILL, (word)child, CONT, 0);
    changed("terminated", child, 0);
    call3(CALL_CLOSE, (word)out, 0, 0);
    child = reader(&out);
    call3(CALL_KILL, (word)child, STOP, 0);
    changed("stopped", child, UNTRACED);
    call3(CALL_KILL, (word)child, KILL, 0);
    changed("killed", child, 0);
    call3(CALL_CLOSE, (word)out, 0, 0);
    // 親の居るグループでは、端末の止めるシグナルでも止まる。
    child = fork_process();
    if (child == 0) {
        call3(CALL_SETPGID, 0, 0, 0);
        call3(CALL_KILL, (word)call3(CALL_GETPID, 0, 0, 0), TSTP, 0);
        leave(6);
    }
    changed("terminal stop", child, UNTRACED);
    call3(CALL_KILL, (word)child, CONT, 0);
    changed("after", child, 0);
    // グループが親を失うと、止まったプロセスは SIGHUP と SIGCONT を受ける (受けなければ、読み終わらない)。
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    child = fork_process();
    if (child == 0) {
        call3(CALL_SETPGID, 0, 0, 0);
        sword grandchild = fork_process();
        if (grandchild == 0) {
            call3(CALL_KILL, (word)call3(CALL_GETPID, 0, 0, 0), STOP, 0);
            pause_for(10000);
            call3(SYS_write, (word)ends[1], (word) "x", 1);
            leave(0);
        }
        changed("grandchild", grandchild, UNTRACED);
        leave(0);
    }
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    changed("middle", child, 0);
    char byte;
    number("hung up", call3(SYS_read, (word)ends[0], (word)&byte, 1));
}

// リンクの指す先の、末尾の `tail` バイトまでを書く。失敗はその答えを書く。
static void pointed(const char *name, const char *path, sword tail) {
    static char answer[512];
    sword got = call4(CALL_READLINKAT, (word)-100, (word)path, (word)answer, sizeof answer);
    number(name, got < 0 ? got : (got < tail ? got : tail));
    if (got > 0) {
        sword from = got < tail ? 0 : got - tail;
        put(answer + from, (word)(got - from));
        put("\n", 1);
    }
}

// `/proc/<番号>` の `cwd` と `root`。
static void places(void) {
    static char path[64];
    number("chdir", call3(CALL_CHDIR, (word) "/dev", 0, 0));
    pointed("cwd", "/proc/self/cwd", 100);
    pointed("root", "/proc/self/root", 100);
    described("/proc/self/cwd", 0x100);
    described("/proc/self/root", 0x100);
    number("through cwd", open_path("/proc/self/cwd/null", 0) >= 0);
    number("through root", open_path("/proc/self/root/dev/null", 0) >= 0);
    number("directory", open_path("/proc/self/cwd", PATH_DIRECTORY) >= 0);
    number("not a directory", open_path("/proc/self/cwd/null/x", 0));
    number("not a link", call4(CALL_READLINKAT, (word)-100, (word)"/proc/self/cwd/.", (word)path, sizeof path));
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        char byte;
        call3(CALL_CHDIR, (word) "/proc", 0, 0);
        call3(SYS_read, (word)ends[0], (word)&byte, 1);
        leave(0);
    }
    pause_for(100);
    proc_path(path, child, "/cwd");
    pointed("child", path, 100);
    pointed("own", "/proc/self/cwd", 100);
    call3(SYS_write, (word)ends[1], (word) "x", 1);
    pause_for(100);
    // (終わって受け取られていないプロセスには、居る所が無い)
    pointed("ended", path, 100);
    reap(child);
    pointed("gone", path, 100);
    // 消した所に居る。
    number("chdir", call3(CALL_CHDIR, (word) "/tmp", 0, 0));
    number("made", call3(CALL_MKDIRAT, (word)-100, (word) "sake_gone", 0700));
    number("entered", call3(CALL_CHDIR, (word) "sake_gone", 0, 0));
    number("removed", call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_gone", 0x200));
    pointed("deleted", "/proc/self/cwd", 100);
}

// `fd` を先頭から読んで示す。0 は `|` にする。
static void content(const char *name, int fd) {
    static char all[256];
    number("lseek", call3(CALL_LSEEK, (word)fd, 0, 0));
    sword got = call3(CALL_READ, (word)fd, (word)all, sizeof all);
    number(name, got);
    for (sword at = 0; at < got; at++)
        if (!all[at]) all[at] = '|';
    if (got > 0) put(all, (word)got);
}

// `/proc/<pid>/comm` と `environ`。
static void titles(void) {
    static char path[64];
    static char own_name[16] = "renamed";
    number("prctl", call5(CALL_PRCTL, 15, (word)own_name, 0, 0, 0));
    int fd = (int)open_path("/proc/self/comm", 2);
    content("comm", fd);
    number("written", call3(SYS_write, (word)fd, (word) "a longer name than fits\n", 24));
    number("here", call3(CALL_LSEEK, (word)fd, 0, 1));
    content("cut", fd);
    number("short", call3(SYS_write, (word)fd, (word) "echo\n", 5));
    content("newline", fd);
    number("nothing", call3(SYS_write, (word)fd, (word) "x", 0));
    content("empty", fd);
    static const char first[] = "first", second[] = "second";
    struct { const void *base; word length; } pieces[2] = {{first, 5}, {second, 6}};
    number("gathered", call3(CALL_WRITEV, (word)fd, (word)pieces, 2));
    content("last", fd);
    number("bad", call3(SYS_write, (word)fd, 16, 4));
    number("from the end", call3(CALL_LSEEK, (word)fd, 0, 2));
    number("positioned", call4(CALL_PWRITE, (word)fd, (word) "x", 1, 0));
    number("truncated", open_path("/proc/self/comm", 01001) >= 0);
    described("/proc/self/comm", 0);
    described("/proc/self/environ", 0);
    int environment = (int)open_path("/proc/self/environ", 0);
    number("environ", environment >= 0);
    number("from the end", call3(CALL_LSEEK, (word)environment, 0, 2));
    content("environment", environment);
    number("again", call3(CALL_READ, (word)environment, (word)path, sizeof path));
    number("write environ", open_path("/proc/self/environ", 1));
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("send comm", call4(CALL_SENDFILE, (word)ends[1], (word)fd, 0, 8));
    number("send environ", call4(CALL_SENDFILE, (word)ends[1], (word)environment, 0, 8));
    number("send to comm", call4(CALL_SENDFILE, (word)fd, (word)open_path("/proc/self/cmdline", 0), 0, 8));
    sword child = fork_process();
    if (child == 0) {
        // (他のプロセスの名前は替えられない)
        number("of parent", call3(SYS_write, (word)fd, (word) "x", 1));
        number("set", call5(CALL_PRCTL, 15, (word) "child", 0, 0, 0));
        // (親が先へ進んでよいことを知らせる。ここより後は、二つの出力が混ざらないように何も書かない)
        call3(SYS_write, (word)ends[1], (word) "x", 1);
        pause_for(300);
        leave(0);
    }
    char byte;
    number("heard", call3(SYS_read, (word)ends[0], (word)&byte, 1));
    proc_path(path, child, "/comm");
    int other = (int)open_path(path, 2);
    content("child", other);
    number("of child", call3(SYS_write, (word)other, (word) "x", 1));
    pause_for(600);
    content("ended", other);
    number("to ended", call3(SYS_write, (word)other, (word) "x", 1));
    reap(child);
    number("lseek", call3(CALL_LSEEK, (word)other, 0, 0));
    number("reaped", call3(CALL_READ, (word)other, (word)path, sizeof path));
    number("to reaped", call3(SYS_write, (word)other, (word) "x", 1));
}

// 記述子の番号 `fd` の `/proc/self/fd` の名前。
static void descriptor_path(char *path, sword fd) {
    proc_path(path, call3(CALL_GETPID, 0, 0, 0), "/fd/");
    word used = 0;
    while (path[used]) used++;
    if (fd >= 10) path[used++] = (char)('0' + fd / 10 % 10);
    path[used++] = (char)('0' + fd % 10);
    path[used] = 0;
}

// `fd` のリンクの指す先を示す。パイプは番号を省く。
static void linked(const char *name, sword fd) {
    static char path[64], to[256];
    descriptor_path(path, fd);
    sword got = call4(CALL_READLINKAT, (word)-100, (word)path, (word)to, sizeof to);
    number(name, got < 0 ? got : 0);
    if (got <= 0) return;
    if (got > 6 && to[0] == 'p' && to[4] == ':') {
        text("pipe\n");
        return;
    }
    if (got > 8 && to[0] == 's' && to[6] == ':') {
        text("socket\n");
        return;
    }
    put(to, (word)got);
    text("\n");
}

// `/proc/self/fd` の列挙の名前を順に並べる。
static void descriptors_listed(void) {
    static _Alignas(8) char entries[1024];
    int fd = (int)open_path("/proc/self/fd", PATH_DIRECTORY);
    number("opened", fd >= 0);
    sword got;
    while ((got = call3(CALL_GETDENTS, (word)fd, (word)entries, sizeof entries)) > 0) {
        for (word at = 0; at < (word)got; at += *(unsigned short *)(entries + at + 16)) {
            const char *name = entries + at + 19;
            word length = 0;
            while (name[length]) length++;
            put(name, length);
            number(" type", *(unsigned char *)(entries + at + 18));
        }
    }
    described("/proc/self/fd", 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}


#ifdef __aarch64__
enum { CALL_SOCKET = 198, CALL_BIND = 200, CALL_GETSOCKNAME = 204, CALL_GETPEERNAME = 205, CALL_LISTEN = 201, CALL_SENDTO = 206, CALL_SENDMSG = 211, CALL_SENDMMSG = 269, CALL_RECVMSG = 212, CALL_RECVFROM = 207, CALL_SHUTDOWN = 210, CALL_ACCEPT = 242, CALL_GETSOCKOPT = 209, CALL_SETSOCKOPT = 208, CALL_SOCKETPAIR = 199, CALL_CONNECT = 203, CALL_DUP = 23, CALL_FCHMOD = 52, CALL_FCHOWN = 55, CALL_UTIMENS = 88 };
#elif defined(__x86_64__)
enum { CALL_SOCKET = 41, CALL_BIND = 49, CALL_GETSOCKNAME = 51, CALL_GETPEERNAME = 52, CALL_LISTEN = 50, CALL_SENDTO = 44, CALL_SENDMSG = 46, CALL_SENDMMSG = 307, CALL_RECVMSG = 47, CALL_RECVFROM = 45, CALL_SHUTDOWN = 48, CALL_ACCEPT = 288, CALL_GETSOCKOPT = 55, CALL_SETSOCKOPT = 54, CALL_SOCKETPAIR = 53, CALL_CONNECT = 42, CALL_DUP = 32, CALL_FCHMOD = 91, CALL_FCHOWN = 93, CALL_UTIMENS = 280 };
#else
enum { CALL_SOCKET = 359, CALL_BIND = 361, CALL_GETSOCKNAME = 367, CALL_GETPEERNAME = 368, CALL_LISTEN = 363, CALL_SENDTO = 369, CALL_SENDMSG = 370, CALL_SENDMMSG = 345, CALL_RECVMSG = 372, CALL_RECVFROM = 371, CALL_SHUTDOWN = 373, CALL_ACCEPT = 364, CALL_GETSOCKOPT = 365, CALL_SETSOCKOPT = 366, CALL_SOCKETPAIR = 360, CALL_CONNECT = 362, CALL_SOCKETS = 102, CALL_DUP = 41, CALL_FCHMOD = 94, CALL_FCHOWN = 207, CALL_UTIMENS = 320 };
#endif

// `struct sockaddr_un`。
struct local_name {
    unsigned short family;
    char path[110];
};

// 待たずに分かることの旗。
static sword polled(sword fd) {
    struct { int fd; short events, returned; } one = {(int)fd, -1, 0};
#ifndef __i386__
    static word none[2];
    sword got = call5(CALL_PPOLL, (word)&one, 1, (word)none, 0, 8);
#else
    sword got = call3(CALL_POLL, (word)&one, 1, 0);
#endif
    return got < 0 ? got : (unsigned short)one.returned;
}
#include "inotify.h"
#include "listings.h"
#include "rights.h"
#include "peers.h"
#include "locks.h"
#include "ppoll.h"
#include "uring.h"
#include "uring_time.h"
#include "uring_poll.h"
#include "uring_net.h"
#include "uring_events.h"
#include "uring_files.h"
#include "limits.h"
#include "tcpoptions.h"
#include "filesize.h"
#include "memlimit.h"
#include "uring_buffers.h"
#include "uring_links.h"
#include "uring_waitall.h"
#include "uring_multi.h"
#include "uring_watch.h"
#include "uring_linktimeout.h"
#include "uring_open.h"
#include "uring_epoll.h"
#include "uring_names.h"
#include "uring_ready.h"
#include "uring_provided.h"
#include "uring_quiet.h"
#include "uring_drain.h"
#include "uring_direct.h"
#include "tmpfile.h"
#include "sharedfile.h"

// 長さ `length` の番地で `fd` をつなぐ。
static void joined(const char *name, sword fd, int family, const char *path, int length) {
    static struct local_name at;
    at.family = (unsigned short)family;
    for (word i = 0; i < sizeof at.path; i++) at.path[i] = 0;
    for (word i = 0; path[i]; i++) at.path[i] = path[i];
    number(name, call3(CALL_CONNECT, (word)fd, (word)&at, (word)length));
}

// 繋がっていないソケットにできることと、できないこと。
static void unconnected(const char *name, sword type) {
    static char path[64], buffer[64];
    static _Alignas(8) unsigned char answer[256];
    static word times[4] = {5, 0, 6, 0};
    sword fd = call3(CALL_SOCKET, 1, (word)type, 0);
    number(name, fd >= 0);
    number("descriptor flags", call3(CALL_FCNTL, (word)fd, 1, 0));
    number("status flags", call3(CALL_FCNTL, (word)fd, 3, 0));
    linked("link", fd);
    descriptor_path(path, fd);
    described(path, 0x100);
    described(path, 0);
    number("statx", call5(CALL_STATX, (word)fd, (word) "", 0x1000, 0x7ff, (word)answer));
    number("mode", *(unsigned short *)(answer + 28));
    number("block", *(unsigned *)(answer + 4));
    number("links", *(unsigned *)(answer + 16));
    number("reopened", open_path(path, 0));
    number("polled", polled(fd));
    number("nonblocking", call3(CALL_FCNTL, (word)fd, 4, 04000));
    number("read", call3(CALL_READ, (word)fd, (word)buffer, 1));
    number("read nothing", call3(CALL_READ, (word)fd, (word)buffer, 0));
    number("write", call3(SYS_write, (word)fd, (word) "x", 1));
    number("write nothing", call3(SYS_write, (word)fd, (word) "x", 0));
    number("seek", call3(CALL_LSEEK, (word)fd, 0, 1));
    number("read at", call5(CALL_PREAD, (word)fd, (word)buffer, 1, 0, 0));
    number("flushed", call3(CALL_FSYNC, (word)fd, 0, 0));
    number("cut", call3(CALL_FTRUNCATE, (word)fd, 0, 0));
    number("listed", call3(CALL_GETDENTS, (word)fd, (word)buffer, sizeof buffer));
    static int waiting = 7;
    number("waiting", call3(SYS_ioctl, (word)fd, 0x541b, (word)&waiting));
    number("bytes", waiting);
    waiting = 7;
    number("unsent", call3(SYS_ioctl, (word)fd, 0x5411, (word)&waiting));
    number("bytes", waiting);
    number("terminal", call3(SYS_ioctl, (word)fd, 0x5401, (word)buffer));
    number("pipe size", call3(CALL_FCNTL, (word)fd, 1032, 0));
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("sent from", call4(CALL_SENDFILE, (word)ends[1], (word)fd, 0, 1));
    sword words = open_path("/proc/self/cmdline", 0);
    number("sent to", call4(CALL_SENDFILE, (word)fd, (word)words, 0, 1));
    call3(CALL_CLOSE, (word)words, 0, 0);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    volume_of("volume", 0, (int)fd, 1);
    number("mode set", call3(CALL_FCHMOD, (word)fd, 0600, 0));
    number("owner kept", call3(CALL_FCHOWN, (word)fd, (word)-1, (word)-1));
    number("timed", call4(CALL_UTIMENS, (word)fd, 0, (word)times, 0));
    call5(CALL_STATX, (word)fd, (word) "", 0x1000, 0x7ff, (word)answer);
    number("mode", *(unsigned short *)(answer + 28));
    number("accessed", *(unsigned *)(answer + 64));
    number("modified", *(unsigned *)(answer + 112));
    // 相手の名前。
    number("short", call3(CALL_CONNECT, (word)fd, (word) "\1\0", 2));
    joined("missing", fd, 1, "/tmp/sake_none", 110);
    joined("file", fd, 1, "/tmp/sake_socket", 110);
    joined("closed file", fd, 1, "/tmp/sake_closed", 110);
    joined("under a file", fd, 1, "/tmp/sake_socket/x", 110);
    joined("relative", fd, 1, "sake_none", 12);
    joined("abstract", fd, 1, "", 8);
    joined("too long", fd, 1, "/tmp/sake_none", 111);
    joined("far too long", fd, 1, "/tmp/sake_none", 129);
    joined("other family", fd, 2, "/tmp/sake_none", 110);
    joined("no family", fd, 0, "", 16);
    number("unreadable", call3(CALL_CONNECT, (word)fd, 16, 110));
    sword copy = call3(CALL_DUP, (word)fd, 0, 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    number("copy polled", polled(copy));
    call3(CALL_CLOSE, (word)copy, 0, 0);
    number("closed", polled(copy));
}

// ファイルの始めの一行。
static void headed(const char *path) {
    static char buffer[256];
    sword fd = open_path(path, 0);
    number("opened", fd >= 0);
    sword got = call3(CALL_READ, (word)fd, (word)buffer, sizeof buffer);
    word end = 0;
    while ((sword)end < got && buffer[end] != '\n') end++;
    put(buffer, end);
    text("\n");
    number("from the end", call3(CALL_LSEEK, (word)fd, 0, 2));
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

// `/proc/net/unix` の見出しと、`fd` のソケットの行の番地より後ろ (番号は実行の仕方で変わる)。
static void listed_socket(sword fd) {
    static char path[64], to[64], table[65536];
    descriptor_path(path, fd);
    sword length = call4(CALL_READLINKAT, (word)-100, (word)path, (word)to, sizeof to);
    sword file = open_path("/proc/net/unix", 0);
    word used = 0;
    sword got;
    while ((got = call3(CALL_READ, (word)file, (word)(table + used), sizeof table - used)) > 0) used += (word)got;
    call3(CALL_CLOSE, (word)file, 0, 0);
    int found = 0;
    for (word start = 0, line = 0; start < used; line++) {
        word end = start;
        while (end < used && table[end] != '\n') end++;
        // (7 番目の欄が `socket:[番号]` の番号と同じ。後ろには名前が続くことがある)
        word field = start;
        for (int i = 0; i < 6; i++) {
            while (field < end && table[field] != ' ') field++;
            while (field < end && table[field] == ' ') field++;
        }
        sword digits = length - 9;
        int same_number = line > 0 && field + (word)digits <= end && (field + (word)digits == end || table[field + digits] == ' ');
        for (sword i = 0; same_number && i < digits; i++) same_number = table[field + i] == to[8 + i];
        word from = start;
        while (from < end && table[from] != ':') from++;
        word upto = field;
        while (upto > from && table[upto - 1] == ' ') upto--;
        if (line == 0) put(table, end);
        if (same_number) put(table + from, upto - from), put(table + field + digits, end - field - (word)digits), found++;
        if (line == 0 || same_number) text("\n");
        start = end + 1;
    }
    number("found", found);
}

static void networks(void) {
    static char to[64];
    sword got = call4(CALL_READLINKAT, (word)-100, (word) "/proc/net", (word)to, sizeof to);
    put(to, got < 0 ? 0 : (word)got);
    text("\n");
    described("/proc/net", 0x100);
    described("/proc/self/net/tcp", 0);
    described("/proc/self/net/unix", 0);
    headed("/proc/net/tcp");
    headed("/proc/net/udp");
    headed("/proc/net/raw");
    for (word type = 1; type <= 5; type++) {
        if (type == 3 || type == 4) continue;
        sword fd = call3(CALL_SOCKET, 1, type, 0);
        listed_socket(fd);
        sword child = fork_process();
        if (child == 0) {
            listed_socket(fd);
            leave(0);
        }
        reap(child);
        call3(CALL_CLOSE, (word)fd, 0, 0);
    }
}

// 組の片方の、読めるものと旗と量。
static void looked(const char *name, sword fd) {
    number(name, polled(fd));
    int waiting = -1;
    call3(SYS_ioctl, (word)fd, 0x541b, (word)&waiting);
    number("waiting", waiting);
}

// つながった流れのソケットの組。
static void pairs(void) {
    static char buffer[80000], source[80000];
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    for (word i = 0; i < sizeof source; i++) source[i] = (char)('a' + i % 26);
    int ends[2] = {-1, -1};
    number("unknown flag", call4(CALL_SOCKETPAIR, 1, 1 | 0x10, 0, (word)ends));
    number("unwritable", call4(CALL_SOCKETPAIR, 1, 1, 0, 16));
    number("unknown protocol", call4(CALL_SOCKETPAIR, 1, 1, 2, (word)ends));
    number("numbers", ends[0] * 100 + ends[1]);
    number("made", call4(CALL_SOCKETPAIR, 1, 1 | 02000000, 0, (word)ends));
    number("numbers", ends[0] * 100 + ends[1]);
    number("descriptor flags", call3(CALL_FCNTL, (word)ends[1], 1, 0));
    linked("link", ends[0]);
    listed_socket(ends[0]);
    looked("empty", ends[0]);
    number("sent", call3(SYS_write, (word)ends[0], (word) "one", 3));
    number("sent", call3(SYS_write, (word)ends[0], (word) "two!", 4));
    number("sent", call3(SYS_write, (word)ends[1], (word) "back", 4));
    looked("filled", ends[1]);
    number("read", call3(CALL_READ, (word)ends[1], (word)buffer, 2));
    number("read", call3(CALL_READ, (word)ends[1], (word)buffer + 2, 100));
    put(buffer, 7);
    text("\n");
    number("seek", call3(CALL_LSEEK, (word)ends[1], 0, 1));
    number("nonblocking", call3(CALL_FCNTL, (word)ends[1], 4, 04000));
    number("read", call3(CALL_READ, (word)ends[1], (word)buffer, 1));
    number("read nothing", call3(CALL_READ, (word)ends[1], (word)buffer, 0));
    // 子は写しを持ち、片方を閉じれば、読む側は終わりを知る。
    number("nonblocking off", call3(CALL_FCNTL, (word)ends[1], 4, 2));
    sword child = fork_process();
    if (child == 0) {
        call3(CALL_CLOSE, (word)ends[1], 0, 0);
        pause_for(50);
        call3(SYS_write, (word)ends[0], (word) "hello", 5);
        leave(0);
    }
    number("waited", call3(CALL_READ, (word)ends[1], (word)buffer, sizeof buffer));
    reap(child);
    // 大きな内容は塊に分かれ、読めない番地に当たった塊は読まれない。
    number("large", call3(SYS_write, (word)ends[0], (word)source, 40000));
    number("large unsent", call3(CALL_READ, (word)ends[1], 16, 100));
    number("large read", call3(CALL_READ, (word)ends[1], (word)buffer, sizeof buffer));
    number("from nowhere", call3(SYS_write, (word)ends[0], 16, 100));
    // 読み残して閉じる。
    number("sent", call3(SYS_write, (word)ends[0], (word) "unread", 6));
    number("sent", call3(SYS_write, (word)ends[1], (word) "kept", 4));
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    listed_socket(ends[0]);
    looked("closed", ends[0]);
    number("read", call3(CALL_READ, (word)ends[0], (word)buffer, 100));
    looked("drained", ends[0]);
    number("read", call3(CALL_READ, (word)ends[0], (word)buffer, 100));
    looked("after reset", ends[0]);
    number("read", call3(CALL_READ, (word)ends[0], (word)buffer, 100));
    child = fork_process();
    if (child == 0) {
        call3(SYS_write, (word)ends[0], (word) "x", 1);
        leave(1);
    }
    reap(child);
    child = fork_process();
    if (child == 0) {
        call3(SYS_write, (word)ends[0], 16, 0);
        leave(1);
    }
    reap(child);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
#ifdef __i386__
    static word arguments[4] = {1, 1, 0, 0};
    arguments[3] = (word)ends;
    number("through socketcall", call3(CALL_SOCKETS, 8, (word)arguments, 0));
    number("numbers", ends[0] * 100 + ends[1]);
#endif
}

// ソケットの節: 作れるが開けず、在る名前として扱う。
static void nodes(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    call3(CALL_CHDIR, (word) "/tmp", 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_node", 0);
    number("umask", call3(CALL_UMASK, 027, 0, 0) >= 0);
    number("made", call4(CALL_MKNODAT, (word)-100, (word) "/tmp/sake_node", 0140777, 0));
    number("again", call4(CALL_MKNODAT, (word)-100, (word) "/tmp/sake_node", 0140777, 0));
    described("/tmp/sake_node", 0x100);
    number("open", open_path("/tmp/sake_node", 0));
    number("open to write", open_path("/tmp/sake_node", 01001));
    number("open as directory", open_path("/tmp/sake_node", PATH_DIRECTORY));
    sword fd = call3(CALL_SOCKET, 1, 1, 0);
    joined("connect", fd, 1, "/tmp/sake_node", 110);
    sword directory = open_path("/tmp", PATH_DIRECTORY);
    sword got;
    int kind = -1;
    static _Alignas(8) char list[4096];
    while ((got = call3(CALL_GETDENTS, (word)directory, (word)list, sizeof list)) > 0) {
        for (sword at = 0; at < got;) {
            const char *entry = list + at;
            if (same(entry + 19, "sake_node")) kind = (unsigned char)entry[18];
            at += *(const unsigned short *)(entry + 16);
        }
    }
    number("listed as", kind);
    number("removed", call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_node", 0));
    call3(CALL_CLOSE, (word)fd, 0, 0);
    call3(CALL_CLOSE, (word)directory, 0, 0);
}

// `bind` と名前を聞く呼び出し。
static void bound(const char *name, sword fd, const char *path, int length) {
    static struct local_name at;
    at.family = 1;
    for (word i = 0; i < sizeof at.path; i++) at.path[i] = 0;
    for (word i = 0; path[i]; i++) at.path[i] = path[i];
    number(name, call3(CALL_BIND, (word)fd, (word)&at, (word)length));
}

// `sockaddr_un` の長さと中身 (0 は `@`)。
static void asked(const char *name, int call, sword fd, int room) {
    static struct local_name at;
    for (word i = 0; i < sizeof at.path; i++) at.path[i] = '#';
    at.family = 0;
    static int length;
    length = room;
    number(name, call3(call, (word)fd, (word)&at, (word)&length));
    number("length", length);
    number("family", at.family);
    for (word i = 0; i < 16; i++) {
        char byte = at.path[i] ? at.path[i] : '@';
        put(&byte, 1);
    }
    text("\n");
}

// ソケットに名前を付ける。
static void naming(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    call3(CALL_CHDIR, (word) "/tmp", 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_bound", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_other", 0);
    call3(CALL_UMASK, 027, 0, 0);
    sword fd = call3(CALL_SOCKET, 1, 1, 0);
    asked("unnamed", CALL_GETSOCKNAME, fd, 110);
    asked("no peer", CALL_GETPEERNAME, fd, 110);
    number("short", call3(CALL_BIND, (word)fd, (word) "\1\0", 1));
    bound("too long", fd, "sake_bound", 111);
    bound("missing directory", fd, "/tmp/sake_none/x", 110);
    bound("bound", fd, "sake_bound", 12);
    described("/tmp/sake_bound", 0x100);
    bound("again", fd, "sake_bound", 12);
    bound("other name", fd, "sake_other", 12);
    described("/tmp/sake_other", 0x100);
    bound("abstract after a name", fd, "", 5);
    asked("named", CALL_GETSOCKNAME, fd, 110);
    asked("cut", CALL_GETSOCKNAME, fd, 4);
    asked("negative", CALL_GETSOCKNAME, fd, -1);
    number("unreadable length", call3(CALL_GETSOCKNAME, (word)fd, (word)fd, 16));
    listed_socket(fd);
    sword other = call3(CALL_SOCKET, 1, 1, 0);
    bound("taken", other, "sake_bound", 12);
    joined("stream", other, 1, "sake_bound", 12);
    sword datagram = call3(CALL_SOCKET, 1, 2, 0);
    joined("wrong type", datagram, 1, "sake_bound", 12);
    static struct local_name abstract = {1, {0, 'a', 'b'}};
    number("abstract", call3(CALL_BIND, (word)other, (word)&abstract, 6));
    asked("abstract name", CALL_GETSOCKNAME, other, 110);
    listed_socket(other);
    sword third = call3(CALL_SOCKET, 1, 1, 0);
    number("abstract taken", call3(CALL_BIND, (word)third, (word)&abstract, 6));
    number("same name, other type", call3(CALL_BIND, (word)datagram, (word)&abstract, 6));
    number("refused", call3(CALL_CONNECT, (word)third, (word)&abstract, 6));
    number("any", call3(CALL_BIND, (word)third, (word) "\1\0", 2));
    number("any again", call3(CALL_BIND, (word)third, (word) "\1\0", 2));
    static struct local_name chosen;
    static int length = sizeof chosen;
    call3(CALL_GETSOCKNAME, (word)third, (word)&chosen, (word)&length);
    number("chosen length", length);
    number("not a socket", call3(CALL_BIND, 1, (word) "\1\0", 2));
    int ends[2] = {-1, -1};
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    asked("peer", CALL_GETPEERNAME, ends[0], 110);
    bound("pair bound", ends[1], "sake_other", 12);
    asked("peer named", CALL_GETPEERNAME, ends[0], 110);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    asked("peer gone", CALL_GETPEERNAME, ends[0], 110);
#ifdef __i386__
    static word arguments[3];
    sword fourth = call3(CALL_SOCKET, 1, 1, 0);
    arguments[0] = (word)fourth, arguments[1] = (word) "\1\0", arguments[2] = 2;
    number("bound through socketcall", call3(CALL_SOCKETS, 2, (word)arguments, 0));
    static struct local_name named;
    static int room = sizeof named;
    arguments[1] = (word)&named, arguments[2] = (word)&room;
    number("name through socketcall", call3(CALL_SOCKETS, 6, (word)arguments, 0));
    number("length", room);
    number("peer through socketcall", call3(CALL_SOCKETS, 7, (word)arguments, 0));
#endif
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_bound", 0);
    number("gone by name", call3(CALL_CONNECT, (word)third, (word) "\1\0none", 110));
    for (word i = 3; i < 12; i++) call3(CALL_CLOSE, i, 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_other", 0);
}

// `sockaddr_un` の長さと中身を返す受け付け。
static sword accepted(const char *name, sword fd, int flags) {
    static struct local_name at;
    for (word i = 0; i < sizeof at.path; i++) at.path[i] = '#';
    static int length;
    length = sizeof at;
    sword got = call4(CALL_ACCEPT, (word)fd, (word)&at, (word)&length, (word)flags);
    number(name, got);
    number("length", length);
    return got;
}

// 名前に接続して、受け付けて、やりとりする。
static void listening(void) {
    static char buffer[64];
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    call3(CALL_CHDIR, (word) "/tmp", 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_listen", 0);
    sword server = call3(CALL_SOCKET, 1, 1, 0);
    number("unnamed", call3(CALL_LISTEN, (word)server, 1, 0));
    number("not listening", call4(CALL_ACCEPT, (word)server, 0, 0, 0));
    bound("bound", server, "sake_listen", 14);
    sword early = call3(CALL_SOCKET, 1, 1, 0);
    joined("before listen", early, 1, "sake_listen", 14);
    sword datagram = call3(CALL_SOCKET, 1, 2, 0);
    number("datagram listen", call3(CALL_LISTEN, (word)datagram, 1, 0));
    number("datagram accept", call4(CALL_ACCEPT, (word)datagram, 0, 0, 0));
    number("listen", call3(CALL_LISTEN, (word)server, 1, 0));
    number("unknown flag", call4(CALL_ACCEPT, (word)server, 0, 0, 1));
    number("nonblocking", call3(CALL_FCNTL, (word)server, 4, 04000));
    number("nothing", call4(CALL_ACCEPT, (word)server, 0, 0, 0));
    number("polled", polled(server));
    number("read", call3(CALL_READ, (word)server, (word)buffer, 1));
    number("write", call3(SYS_write, (word)server, (word) "x", 1));
    int waiting = -1;
    number("waiting", call3(SYS_ioctl, (word)server, 0x541b, (word)&waiting));
    number("self", 0);
    joined("connect itself", server, 1, "sake_listen", 14);
    sword one = call3(CALL_SOCKET, 1, 1, 0);
    number("nonblocking client", call3(CALL_FCNTL, (word)one, 4, 04000));
    joined("first", one, 1, "sake_listen", 14);
    joined("again", one, 1, "sake_listen", 14);
    number("polled", polled(server));
    number("client", polled(one));
    asked("peer", CALL_GETPEERNAME, one, 110);
    number("sent", call3(SYS_write, (word)one, (word) "early", 5));
    listed_socket(server);
    sword two = call3(CALL_SOCKET, 1, 1 | 04000, 0);
    joined("second", two, 1, "sake_listen", 14);
    sword three = call3(CALL_SOCKET, 1, 1 | 04000, 0);
    joined("full", three, 1, "sake_listen", 14);
    sword first = accepted("accept", server, 02000000);
    number("descriptor flags", call3(CALL_FCNTL, (word)first, 1, 0));
    number("status flags", call3(CALL_FCNTL, (word)first, 3, 0));
    asked("own", CALL_GETSOCKNAME, first, 110);
    listed_socket(first);
    number("read", call3(CALL_READ, (word)first, (word)buffer, sizeof buffer));
    put(buffer, 5);
    text("\n");
    joined("room again", three, 1, "sake_listen", 14);
    // 閉じると、受け付けを待つ接続は切れる。
    number("sent", call3(SYS_write, (word)one, (word) "x", 1));
    call3(CALL_CLOSE, (word)server, 0, 0);
    number("waiting side", polled(two));
    number("read", call3(CALL_READ, (word)two, (word)buffer, 1));
    number("read", call3(CALL_READ, (word)two, (word)buffer, 1));
    joined("after close", three, 1, "sake_listen", 14);
    number("accepted side", call3(CALL_READ, (word)first, (word)buffer, 1));
    asked("accepted name", CALL_GETSOCKNAME, first, 110);
    for (word i = 3; i < 16; i++) call3(CALL_CLOSE, i, 0, 0);
    // 子が受け付け、親が後からつなぐ。列が一杯なら、受け付けまで待つ。
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_listen", 0);
    server = call3(CALL_SOCKET, 1, 1, 0);
    bound("bound", server, "sake_listen", 14);
    number("listen", call3(CALL_LISTEN, (word)server, 0, 0));
    sword child = fork_process();
    if (child == 0) {
        for (int i = 0; i < 2; i++) {
            pause_for(50);
            sword got = call4(CALL_ACCEPT, (word)server, 0, 0, 0);
            sword length = call3(CALL_READ, (word)got, (word)buffer, sizeof buffer);
            call3(SYS_write, (word)got, (word)buffer, (word)length);
            call3(CALL_CLOSE, (word)got, 0, 0);
        }
        leave(0);
    }
    one = call3(CALL_SOCKET, 1, 1, 0);
    two = call3(CALL_SOCKET, 1, 1, 0);
    joined("first", one, 1, "sake_listen", 14);
    call3(SYS_write, (word)one, (word) "one", 3);
    joined("waits for room", two, 1, "sake_listen", 14);
    call3(SYS_write, (word)two, (word) "two", 3);
    number("echoed", call3(CALL_READ, (word)one, (word)buffer, sizeof buffer));
    number("echoed", call3(CALL_READ, (word)two, (word)buffer, sizeof buffer));
    number("ended", call3(CALL_READ, (word)two, (word)buffer, sizeof buffer));
    reap(child);
#ifdef __i386__
    static word arguments[4];
    arguments[0] = (word)server, arguments[1] = 5;
    number("listen through socketcall", call3(CALL_SOCKETS, 4, (word)arguments, 0));
    sword four = call3(CALL_SOCKET, 1, 1, 0);
    joined("connect", four, 1, "sake_listen", 14);
    arguments[1] = 0, arguments[2] = 0;
    number("accept through socketcall", call3(CALL_SOCKETS, 5, (word)arguments, 0) > 0);
    sword five = call3(CALL_SOCKET, 1, 1, 0);
    joined("connect", five, 1, "sake_listen", 14);
    arguments[3] = 1;
    number("accept4 through socketcall", call3(CALL_SOCKETS, 18, (word)arguments, 0));
#endif
    for (word i = 3; i < 16; i++) call3(CALL_CLOSE, i, 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_listen", 0);
}

static sword six(word number, word a, word b, word c, word d, word e, word f);

static sword sent_to(sword fd, const void *data, word length, int flags, const void *to, int size) {
    return six(CALL_SENDTO, (word)fd, (word)data, length, (word)flags, (word)to, (word)size);
}

static sword received(const char *name, sword fd, word length, int flags) {
    static char buffer[64];
    sword got = six(CALL_RECVFROM, (word)fd, (word)buffer, length, (word)flags, 0, 0);
    number(name, got);
    if (got > 0) put(buffer, (word)got), text("\n");
    return got;
}

static void flags_of(sword first, sword second) {
    number("first", polled(first));
    number("second", polled(second));
}

// `send`・`recv`・`shutdown`。
static void messages(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int ends[2] = {-1, -1};
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    number("how", call3(CALL_SHUTDOWN, (word)ends[0], 3, 0));
    number("not a socket", call3(CALL_SHUTDOWN, 1, 0, 0));
    number("send", sent_to(ends[0], "abcdef", 6, 0, 0, 0));
    received("peek two", ends[1], 2, 2);
    received("peek all", ends[1], 64, 2);
    received("three", ends[1], 3, 0);
    received("rest", ends[1], 64, 0x40);
    received("nothing", ends[1], 64, 0x40);
    number("first chunk", sent_to(ends[0], "ab", 2, 0x8000, 0, 0));
    number("second chunk", sent_to(ends[0], "cd", 2, 0x4000, 0, 0));
    received("across", ends[1], 64, 2);
    received("across", ends[1], 64, 0);
    number("unreadable", sent_to(ends[0], (void *)16, 4, 0, 0, 0));
    number("write shut", call3(CALL_SHUTDOWN, (word)ends[0], 1, 0));
    flags_of(ends[0], ends[1]);
    number("after shut", sent_to(ends[0], "x", 1, 0x4000, 0, 0));
    received("end", ends[1], 4, 0);
    number("other way", sent_to(ends[1], "back", 4, 0, 0, 0));
    received("back", ends[0], 64, 0);
    number("read shut", call3(CALL_SHUTDOWN, (word)ends[0], 0, 0));
    flags_of(ends[0], ends[1]);
    number("to the shut side", sent_to(ends[1], "x", 1, 0x4000, 0, 0));
    received("end", ends[0], 4, 0);
    received("end without waiting", ends[0], 4, 0x40);
    sword child = fork_process();
    if (child == 0) {
        sent_to(ends[1], "x", 1, 0, 0, 0);
        leave(1);
    }
    reap(child);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    // 読み残しがあるうちに受ける向きを閉じる。
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    sent_to(ends[0], "kept", 4, 0, 0, 0);
    number("shut", call3(CALL_SHUTDOWN, (word)ends[1], 0, 0));
    number("refused", sent_to(ends[0], "x", 1, 0x4000, 0, 0));
    received("kept", ends[1], 9, 0);
    received("end", ends[1], 9, 0);
    flags_of(ends[0], ends[1]);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    // 番地。
    static struct local_name from;
    static int length = sizeof from;
    static char buffer[16];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    sent_to(ends[0], "hi", 2, 0, 0, 0);
    number("with address", six(CALL_RECVFROM, (word)ends[1], (word)buffer, 9, 0, (word)&from, (word)&length));
    number("length", length);
    number("addressed", sent_to(ends[0], "x", 1, 0, &from, sizeof from));
    bound("named", ends[0], "", 5);
    sent_to(ends[0], "yo", 2, 0, 0, 0);
    length = sizeof from;
    number("from a name", six(CALL_RECVFROM, (word)ends[1], (word)buffer, 9, 0, (word)&from, (word)&length));
    number("length", length);
    number("family", from.family);
    // 子が送るまで、受けるのを待つ。
    child = fork_process();
    if (child == 0) {
        pause_for(50);
        sent_to(ends[0], "late", 4, 0, 0, 0);
        leave(0);
    }
    received("nothing asked", ends[1], 0, 0);
    received("late", ends[1], 9, 0);
    reap(child);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    received("peer closed", ends[1], 9, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    sword alone = call3(CALL_SOCKET, 1, 1, 0);
    number("unconnected send", sent_to(alone, "x", 1, 0x4000, 0, 0));
    number("unconnected addressed", sent_to(alone, "x", 1, 0x4000, &from, 4));
    received("unconnected receive", alone, 1, 0);
    number("shut alone", call3(CALL_SHUTDOWN, (word)alone, 2, 0));
    number("polled", polled(alone));
    received("unconnected receive", alone, 1, 0);
    call3(CALL_CLOSE, (word)alone, 0, 0);
#ifdef __i386__
    static word arguments[6];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    arguments[0] = (word)ends[0], arguments[1] = (word) "via", arguments[2] = 3, arguments[3] = 0;
    number("send through socketcall", call3(CALL_SOCKETS, 9, (word)arguments, 0));
    number("sendto through socketcall", call3(CALL_SOCKETS, 11, (word)arguments, 0));
    arguments[0] = (word)ends[1], arguments[1] = (word)buffer, arguments[2] = 3;
    number("recv through socketcall", call3(CALL_SOCKETS, 10, (word)arguments, 0));
    number("recvfrom through socketcall", call3(CALL_SOCKETS, 12, (word)arguments, 0));
    arguments[1] = 2;
    number("shutdown through socketcall", call3(CALL_SOCKETS, 13, (word)arguments, 0));
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
#endif
    number("done", 0);
}

static sword to_name(sword fd, const char *data, word length, int flags, const struct local_name *to) {
    return six(CALL_SENDTO, (word)fd, (word)data, length, (word)flags, (word)to, 6);
}

// 送り手の名前の長さと中身も書く。
static void receipt(const char *name, sword fd, word room, int flags) {
    static char buffer[16];
    static struct local_name from;
    static int length;
    length = sizeof from;
    sword got = six(CALL_RECVFROM, (word)fd, (word)buffer, room, (word)flags, (word)&from, (word)&length);
    number(name, got);
    if (got > 0 && got <= (sword)room) put(buffer, (word)got), text("\n");
    number("from length", length);
    if (got >= 0 && length >= 4) put(from.path + 1, 1), text("\n");
}

// 伝文のソケット。
static void datagrams(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    call3(CALL_CHDIR, (word) "/tmp", 0, 0);
    int ends[2] = {-1, -1};
    number("pair", call4(CALL_SOCKETPAIR, 1, 2, 0, (word)ends));
    number("abc", sent_to(ends[0], "abc", 3, 0, 0, 0));
    number("empty", sent_to(ends[0], "", 0, 0, 0, 0));
    number("de", call3(CALL_WRITE, (word)ends[0], (word) "de", 2));
    received("peek one", ends[1], 1, 2);
    received("peek its length", ends[1], 1, 0x22);
    received("two", ends[1], 2, 0);
    received("empty one", ends[1], 9, 0);
    received("cut", ends[1], 1, 0x20);
    received("nothing", ends[1], 9, 0x40);
    number("out of band", sent_to(ends[0], "x", 1, 1, 0, 0));
    static char piece[2][2] = {{'1', '2'}, {'3', '4'}};
    static struct { const void *base; word length; } pieces[2];
    pieces[0].base = piece[0], pieces[0].length = 2, pieces[1].base = piece[1], pieces[1].length = 2;
    number("gathered", call3(CALL_WRITEV, (word)ends[0], (word)pieces, 2));
    static char read[9];
    number("read one", call3(CALL_READ, (word)ends[1], (word)read, 9));
    put(read, 4), text("\n");
    number("nothing asked", call3(CALL_READ, (word)ends[1], (word)read, 0));
    number("write shut", call3(CALL_SHUTDOWN, (word)ends[0], 1, 0));
    flags_of(ends[0], ends[1]);
    number("after shut", sent_to(ends[0], "x", 1, 0, 0, 0));
    received("not an end", ends[1], 9, 0x40);
    number("read shut", call3(CALL_SHUTDOWN, (word)ends[0], 0, 0));
    flags_of(ends[0], ends[1]);
    number("to the shut side", sent_to(ends[1], "x", 1, 0, 0, 0));
    received("shut without waiting", ends[0], 9, 0x40);
    received("shut waiting", ends[0], 9, 0);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    number("peer closed", sent_to(ends[1], "x", 1, 0, 0, 0));
    number("again", sent_to(ends[1], "x", 1, 0, 0, 0));
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    call4(CALL_SOCKETPAIR, 1, 2, 0, (word)ends);
    sent_to(ends[0], "zz", 2, 0, 0, 0);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    received("queued", ends[1], 9, 0x40);
    received("after queued", ends[1], 9, 0x40);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);

    static struct local_name server = {1, {0, 's'}}, client = {1, {0, 'c'}}, other = {1, {0, 'd'}}, nothing = {1, {0, 'n'}};
    sword s = call3(CALL_SOCKET, 1, 2, 0), c = call3(CALL_SOCKET, 1, 2, 0), d = call3(CALL_SOCKET, 1, 2, 0);
    number("polled alone", polled(s));
    number("unconnected", sent_to(c, "x", 1, 0, 0, 0));
    received("unconnected receive", c, 9, 0x40);
    number("missing", to_name(c, "x", 1, 0, &nothing));
    number("short address", six(CALL_SENDTO, (word)c, (word) "x", 1, 0, (word)&server, 1));
    number("bind s", call3(CALL_BIND, (word)s, (word)&server, 4));
    number("bind d", call3(CALL_BIND, (word)d, (word)&other, 4));
    listed_socket(s);
    number("anonymous", sent_to(c, "hello", 5, 0, &server, 4));
    receipt("anonymous", s, 9, 0);
    number("bind c", call3(CALL_BIND, (word)c, (word)&client, 4));
    number("named", sent_to(c, "hi", 2, 0, &server, 4));
    receipt("named", s, 9, 0);
    number("connect", call3(CALL_CONNECT, (word)c, (word)&server, 4));
    listed_socket(s);
    listed_socket(c);
    flags_of(c, s);
    number("send connected", sent_to(c, "one", 3, 0, 0, 0));
    number("addressed while connected", sent_to(c, "two", 3, 0, &other, 4));
    receipt("one", s, 9, 0);
    receipt("two", d, 9, 0);
    number("to a connected other", sent_to(d, "x", 1, 0, &client, 4));
    number("connect to a connected other", call3(CALL_CONNECT, (word)d, (word)&client, 4));
    asked("peer", CALL_GETPEERNAME, c, 8);
    static int ask = 110;
    static struct local_name got;
    number("no peer", call3(CALL_GETPEERNAME, (word)s, (word)&got, (word)&ask));
    sword stream = call3(CALL_SOCKET, 1, 1, 0);
    number("listen", call3(CALL_LISTEN, (word)s, 1, 0));
    number("path", call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_datagrams", 0) > -100);
    bound("by path", stream, "sake_datagrams", 17);
    number("datagram to stream", six(CALL_SENDTO, (word)d, (word) "x", 1, 0, (word) "\1\0sake_datagrams", 17));
    number("unlink", call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_datagrams", 0));
    // 相手を替えると、届いていた伝文は捨てる。
    call4(CALL_SOCKETPAIR, 1, 2, 0, (word)ends);
    sent_to(ends[1], "q", 1, 0, 0, 0);
    number("reconnect", call3(CALL_CONNECT, (word)ends[0], (word)&other, 4));
    number("polled reset", polled(ends[1]));
    number("reset", sent_to(ends[1], "x", 1, 0, 0, 0));
    number("refused by the other", sent_to(ends[1], "x", 1, 0, 0, 0));
    received("purged", ends[0], 9, 0x40);
    static struct local_name none;
    number("disconnect", call3(CALL_CONNECT, (word)c, (word)&none, 4));
    number("send", sent_to(c, "x", 1, 0, 0, 0));
    call3(CALL_CONNECT, (word)c, (word)&server, 4);
    call3(CALL_CLOSE, (word)s, 0, 0);
    number("send to closed", sent_to(c, "x", 1, 0, 0, 0));
    number("send again", sent_to(c, "x", 1, 0, 0, 0));
    number("closed by name", sent_to(d, "x", 1, 0, &server, 4));
    number("done", 0);
}

// 互いを相手にしていない伝文の列の上限。上限は Linux の設定 (net.unix.max_dgram_qlen) で変わるので、本物とは比べず、
// 既定の 10 で本物が答えたものと比べる。
static void queues(void) {
    static struct local_name server = {1, {0, 's'}};
    sword s = call3(CALL_SOCKET, 1, 2, 0), c = call3(CALL_SOCKET, 1, 2, 0), d = call3(CALL_SOCKET, 1, 2, 0);
    number("bind", call3(CALL_BIND, (word)s, (word)&server, 4));
    number("connect", call3(CALL_CONNECT, (word)c, (word)&server, 4));
    word sent = 0;
    while (sent_to(d, "x", 1, 0x40, &server, 4) == 1) sent++;
    number("queue", sent);
    number("full", sent_to(d, "x", 1, 0x40, &server, 4));
    number("connected while full", sent_to(c, "x", 1, 0x40, 0, 0));
    number("polled full", polled(c));
    // 子が読むまで、送るのを待つ。
    sword child = fork_process();
    if (child == 0) {
        pause_for(50);
        static char one[9];
        // (待っていた親と順番を争わないように、子は何も書かない)
        leave(call3(CALL_READ, (word)s, (word)one, 9) != 1);
    }
    number("after the read", sent_to(c, "y", 1, 0, 0, 0));
    reap(child);
    number("done", 0);
}

// ホストの相手につないで、送って、答えを待って、終わりを読む (sake だけの場面)。
static void hosted(void) {
    static struct local_name host = {1, {0, 'h', 'o', 's', 't'}};
    static char buffer[16];
    sword fd = call3(CALL_SOCKET, 1, 1, 0);
    number("connect", call3(CALL_CONNECT, (word)fd, (word)&host, 7));
    number("send", sent_to(fd, "ping", 4, 0, 0, 0));
    sword got = call3(CALL_READ, (word)fd, (word)buffer, sizeof buffer);
    number("answer", got);
    if (got > 0) put(buffer, (word)got), text("\n");
    number("end", call3(CALL_READ, (word)fd, (word)buffer, sizeof buffer));
}

struct message_header {
    void *name;
    word name_length;
    void *pieces;
    word count;
    void *control;
    word control_length;
    word flags;
};

// `recvmsg` の答えと、書かれた欄。
static void message_in(const char *name, sword fd, struct message_header *header, int flags) {
    static char first[3], second[64];
    static struct { void *base; word length; } pieces[2];
    pieces[0].base = first, pieces[0].length = 3, pieces[1].base = second, pieces[1].length = sizeof second;
    header->pieces = pieces, header->count = 2, header->flags = 0x1234;
    sword got = call3(CALL_RECVMSG, (word)fd, (word)header, (word)flags);
    number(name, got);
    if (got > 0) put(first, got < 3 ? (word)got : 3), put(second, got > 3 ? (word)got - 3 : 0), text("\n");
    number("name length", (int)header->name_length);
    number("control length", (sword)header->control_length);
    number("flags", (int)header->flags);
}

// 本物の Linux で i386 と x86-64 の場面を続けて比べるので、port は CPU ごとにずらす (前の場面の TIME_WAIT の port は、取り直せない)。
#ifdef __x86_64__
#define PORT(number) ((number) + 100)
#else
#define PORT(number) (number)
#endif

// `sockaddr_in`。番地と port は通信の順。
struct internet_name { unsigned short family, port; unsigned char address[4], rest[8]; };

static unsigned short swapped(unsigned short value) { return (unsigned short)(value << 8 | value >> 8); }

static void internet_bound(const char *name, sword fd, unsigned short family, word last, unsigned short port, int length) {
    static struct internet_name at;
    at = (struct internet_name){family, swapped(port), {(unsigned char)(last >> 24), (unsigned char)(last >> 16), (unsigned char)(last >> 8), (unsigned char)last}, {0}};
    number(name, call3(CALL_BIND, (word)fd, (word)&at, (word)length));
}

// 名前を聞いて、長さと家族と番地と、port が 0 か、決めた番号か、選ぶ範囲かを書く。
static void internet_asked(const char *name, int call, sword fd, int room) {
    static struct internet_name at;
    for (word i = 0; i < sizeof at; i++) ((unsigned char *)&at)[i] = 0x23;
    int length = room;
    sword got = call3(call, (word)fd, (word)&at, (word)&length);
    number(name, got);
    if (got < 0) return;
    number("length", length);
    number("family", at.family);
    for (int i = 0; i < 4; i++) number("address", at.address[i]);
    number("rest", at.rest[0]);
    word port = swapped(at.port);
    number("chosen", port >= 32768 && port <= 60999);
    number("fixed", port == PORT(27911) ? 1 : port == 0 ? 0 : 2);
}

// `AF_INET` の流れのソケットの、番地と port。
static void internet(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    static const word asked_sockets[][2] = {{1, 17}, {1, 300}, {1, (word)-1}, {4, 0}, {5, 0}, {3, 0}, {3, 6}, {10, 0}, {11, 0}};
    for (word i = 0; i < sizeof asked_sockets / sizeof asked_sockets[0]; i++) number("refused", call3(CALL_SOCKET, 2, asked_sockets[i][0], asked_sockets[i][1]));
    static int ends[2];
    number("pair", call4(CALL_SOCKETPAIR, 2, 1, 0, (word)ends));
    sword fd = call3(CALL_SOCKET, 2, 1, 0);
    sword other = call3(CALL_SOCKET, 2, 1 | 04000 | 02000000, 6);
    number("descriptor flags", call3(CALL_FCNTL, (word)other, 1, 0));
    number("status flags", call3(CALL_FCNTL, (word)other, 3, 0));
    listed_socket(fd);
    number("polled", polled(fd));
    static char byte[1];
    number("read nothing", call3(CALL_READ, (word)fd, (word)byte, 0));
    number("read", call3(CALL_READ, (word)fd, (word)byte, 1));
    for (word size = 0; size < 2; size++) {
        sword child = fork_process();
        if (child == 0) leave(call3(SYS_write, (word)fd, (word)byte, size) < 0 ? 1 : 2);
        int status = 0;
        wait_for(child, &status, 0);
        number("written", status);
    }
    internet_asked("unbound", CALL_GETSOCKNAME, fd, 16);
    internet_asked("peer", CALL_GETPEERNAME, fd, 16);
    internet_bound("short", fd, 2, 0x7F000001, PORT(27911), 15);
    internet_bound("too long", fd, 2, 0x7F000001, PORT(27911), 129);
    internet_bound("unix", fd, 1, 0x7F000001, PORT(27911), 16);
    internet_bound("unspecified", fd, 0, 0x7F000001, PORT(27911), 16);
    internet_bound("foreign", fd, 2, 0x0A636363, 0, 16);
    internet_bound("privileged", fd, 2, 0x7F000001, 80, 16);
    internet_bound("bound", fd, 2, 0x7F000001, PORT(27911), 16);
    internet_bound("again", fd, 2, 0x7F000001, PORT(27911), 16);
    internet_bound("privileged again", fd, 2, 0x7F000001, 80, 16);
    internet_asked("named", CALL_GETSOCKNAME, fd, 16);
    internet_asked("cut", CALL_GETSOCKNAME, fd, 8);
    internet_bound("same", other, 2, 0x7F000001, PORT(27911), 16);
    internet_bound("any", other, 2, 0, PORT(27911), 16);
    internet_bound("other address", other, 2, 0x7F000002, PORT(27911), 20);
    sword third = call3(CALL_SOCKET, 2, 1, 0);
    internet_bound("chosen", third, 0, 0, 0, 16);
    internet_asked("named", CALL_GETSOCKNAME, third, 16);
    sword copy = call3(CALL_DUP, (word)fd, 0, 0);
    call3(CALL_CLOSE, (word)fd, 0, 0);
    sword fourth = call3(CALL_SOCKET, 2, 1, 0);
    internet_bound("held", fourth, 2, 0x7F000001, PORT(27911), 16);
    call3(CALL_CLOSE, (word)copy, 0, 0);
    internet_bound("released", fourth, 2, 0x7F000001, PORT(27911), 16);
}

static sword six(word number, word a, word b, word c, word d, word e, word f);

static struct internet_name loopback(word last, unsigned short port) {
    return (struct internet_name){2, swapped(port), {(unsigned char)(last >> 24), (unsigned char)(last >> 16), (unsigned char)(last >> 8), (unsigned char)last}, {0}};
}

static sword dialled(sword fd, word last, unsigned short port) {
    static struct internet_name at;
    at = loopback(last, port);
    return call3(CALL_CONNECT, (word)fd, (word)&at, sizeof at);
}

static void state(const char *name, sword fd) {
    int waiting = -1;
    text(name);
    number(" polled", polled(fd));
    call3(SYS_ioctl, (word)fd, 0x541b, (word)&waiting);
    number(" waiting", waiting);
}

static sword said(sword fd, const char *data, word length) { return six(CALL_SENDTO, (word)fd, (word)data, length, 0x4000, 0, 0); }

static void heard(const char *name, sword fd, word length, int flags) {
    static char buffer[64];
    sword got = six(CALL_RECVFROM, (word)fd, (word)buffer, length, (word)flags, 0, 0);
    number(name, got);
    if (got > 0) put(buffer, (word)got), text("\n");
}

// つながった組を一つ作る。
static void couple(sword server, int *client, int *end) {
    *client = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("connect", dialled(*client, 0x7F000001, PORT(27912)));
    *end = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    number("accepted", *end > 0);
}

// `AF_INET` の流れの、待ち受け・接続・送受信・閉じ方。
static void internet_talk(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int server = (int)call3(CALL_SOCKET, 2, 1 | 04000, 0);
    internet_bound("bound", server, 2, 0x7F000001, PORT(27912), 16);
    number("accept early", call4(CALL_ACCEPT, (word)server, 0, 0, 0));
    number("listen", call3(CALL_LISTEN, (word)server, 8, 0));
    number("listen again", call3(CALL_LISTEN, (word)server, 8, 0));
    state("listening", server);
    number("accept nothing", call4(CALL_ACCEPT, (word)server, 0, 0, 0));
    internet_asked("listening peer", CALL_GETPEERNAME, server, 16);
    int client = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("connect", dialled(client, 0, PORT(27912)));
    state("pending server", server);
    state("pending client", client);
    number("connect again", dialled(client, 0x7F000001, PORT(27912)));
    number("listen connected", call3(CALL_LISTEN, (word)client, 8, 0));
    static struct internet_name from, mine;
    static int length, own;
    length = sizeof from, own = sizeof mine;
    int end = (int)call4(CALL_ACCEPT, (word)server, (word)&from, (word)&length, 0);
    number("accepted", end > 0);
    number("from length", length);
    number("from family", from.family);
    for (int i = 0; i < 4; i++) number("from address", from.address[i]);
    call3(CALL_GETSOCKNAME, (word)client, (word)&mine, (word)&own);
    number("from port", from.port == mine.port);
    internet_asked("client name", CALL_GETSOCKNAME, client, 16);
    internet_asked("client peer", CALL_GETPEERNAME, client, 16);
    internet_asked("end name", CALL_GETSOCKNAME, end, 16);
    internet_asked("server name", CALL_GETSOCKNAME, server, 16);
    heard("nothing", end, 9, 0x40);
    number("send", said(client, "hello", 5));
    state("end", end);
    int unsent = -1;
    call3(SYS_ioctl, (word)client, 0x5411, (word)&unsent);
    number("unsent", unsent);
    heard("peek", end, 9, 2);
    static char room_for_read[64];
    heard("part", end, 2, 0);
    number("read", call3(CALL_READ, (word)end, (word)room_for_read, 64));
    static struct internet_name other;
    other = loopback(0x7F000001, 9);
    number("send to", six(CALL_SENDTO, (word)client, (word) "ab", 2, 0x4000, (word)&other, sizeof other));
    static char room[16];
    length = 16;
    number("received from", six(CALL_RECVFROM, (word)end, (word)room, 16, 0, (word)&from, (word)&length));
    number("no sender", length);
    number("write", call3(SYS_write, (word)end, (word) "xyz", 3));
    heard("reply", client, 9, 0);
    number("shut write", call3(CALL_SHUTDOWN, (word)client, 1, 0));
    state("shut client", client);
    state("shut end", end);
    heard("after shut", end, 9, 0);
    number("send after shut", said(client, "z", 1));
    number("still send", said(end, "z", 1));
    heard("still read", client, 9, 0);
    number("shut other", call3(CALL_SHUTDOWN, (word)end, 1, 0));
    state("both client", client);
    state("both end", end);
    internet_asked("both peer", CALL_GETPEERNAME, client, 16);
    call3(CALL_CLOSE, (word)client, 0, 0);
    call3(CALL_CLOSE, (word)end, 0, 0);

    couple(server, &client, &end);
    number("shut read", call3(CALL_SHUTDOWN, (word)client, 0, 0));
    state("unread client", client);
    state("unread end", end);
    heard("unread", client, 9, 0);
    number("send to unread", said(end, "q", 1));
    heard("unread then", client, 9, 0);
    call3(CALL_CLOSE, (word)client, 0, 0);
    call3(CALL_CLOSE, (word)end, 0, 0);

    couple(server, &client, &end);
    call3(CALL_CLOSE, (word)end, 0, 0);
    state("left", client);
    number("first send", said(client, "a", 1));
    state("told", client);
    heard("after reset", client, 9, 0);
    number("second send", said(client, "a", 1));
    internet_asked("gone name", CALL_GETSOCKNAME, client, 16);
    internet_asked("gone peer", CALL_GETPEERNAME, client, 16);
    sword child = fork_process();
    if (child == 0) leave(call3(SYS_write, (word)client, (word) "a", 1) < 0 ? 1 : 2);
    int status = 0;
    wait_for(child, &status, 0);
    number("piped", status);
    call3(CALL_CLOSE, (word)client, 0, 0);

    couple(server, &client, &end);
    number("send", said(client, "unread", 6));
    call3(CALL_CLOSE, (word)end, 0, 0);
    state("reset", client);
    number("send after reset", said(client, "a", 1));
    heard("then", client, 9, 0);
    call3(CALL_CLOSE, (word)client, 0, 0);

    // 列が一杯の間の接続は、受け付けで空くまで待つ。
    number("narrow", call3(CALL_LISTEN, (word)server, 0, 0));
    int first = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("first", dialled(first, 0x7F000001, PORT(27912)));
    child = fork_process();
    if (child == 0) {
        int second = (int)call3(CALL_SOCKET, 2, 1, 0);
        leave(dialled(second, 0x7F000001, PORT(27912)) == 0 && said(second, "late", 4) == 4 ? 0 : 1);
    }
    pause_for(100);
    end = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    number("accepted first", end > 0);
    number("blocking", call3(CALL_FCNTL, (word)server, 4, 0));
    int second = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    number("accepted second", second > 0);
    number("connect listening", dialled(server, 0x7F000001, PORT(27912)));
    heard("late", second, 9, 0);
    wait_for(child, &status, 0);
    number("child", status);

    // 相手の列に入り切らない送りは、読まれるのを待って全部送る。
    static char big[5 << 20];
    child = fork_process();
    if (child == 0) {
        call3(CALL_CLOSE, (word)end, 0, 0);
        word total = 0;
        sword got;
        while (total < sizeof big && (got = call3(CALL_READ, (word)first, (word)big, sizeof big)) > 0) total += (word)got;
        leave(total == sizeof big ? 0 : 1);
    }
    number("big", call3(SYS_write, (word)end, (word)big, sizeof big) == (sword)sizeof big);
    wait_for(child, &status, 0);
    number("drained", status);
    call3(CALL_CLOSE, (word)first, 0, 0);
    call3(CALL_CLOSE, (word)end, 0, 0);
    call3(CALL_CLOSE, (word)second, 0, 0);

    number("listen", call3(CALL_LISTEN, (word)server, 8, 0));
    client = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("connect", dialled(client, 0x7F000001, PORT(27912)));
    call3(CALL_CLOSE, (word)server, 0, 0);
    state("abandoned", client);
    heard("abandoned read", client, 9, 0);
    heard("abandoned again", client, 9, 0);
    call3(CALL_CLOSE, (word)client, 0, 0);

    client = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("refused", dialled(client, 0x7F000001, PORT(27913)));
    internet_asked("refused name", CALL_GETSOCKNAME, client, 16);
    internet_asked("refused peer", CALL_GETPEERNAME, client, 16);
    number("refused send", said(client, "a", 1));
    heard("refused read", client, 9, 0);
    number("shut unconnected", call3(CALL_SHUTDOWN, (word)client, 2, 0));
    number("accept unconnected", call4(CALL_ACCEPT, (word)client, 0, 0, 0));
    number("listen unbound", call3(CALL_LISTEN, (word)call3(CALL_SOCKET, 2, 1, 0), 8, 0));
}

// `SO_ERROR` などの設定を聞く。
static void setting(const char *name, sword fd, int option) {
    static int value, length;
    value = -1, length = sizeof value;
    number(name, six(CALL_GETSOCKOPT, (word)fd, 1, (word)option, (word)&value, (word)&length, 0));
    number("value", value);
    number("length", length);
}

// 待たない接続と、その成り行き。
static void internet_waiting(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int server = (int)call3(CALL_SOCKET, 2, 1, 0);
    setting("kind", server, 3);
    setting("domain", server, 39);
    setting("protocol", server, 38);
    setting("not listening", server, 30);
    internet_bound("bound", server, 2, 0x7F000001, PORT(27914), 16);
    number("listen", call3(CALL_LISTEN, (word)server, 8, 0));
    setting("listening", server, 30);
    setting("error", server, 4);
    for (int refused = 0; refused < 2; refused++) {
        unsigned short port = refused ? PORT(27915) : PORT(27914);
        int client = (int)call3(CALL_SOCKET, 2, 1 | 04000, 0);
        number("first", dialled(client, 0x7F000001, port));
        state("asked", client);
        setting("error", client, 4);
        setting("error again", client, 4);
        state("told", client);
        number("again", dialled(client, 0x7F000001, port));
        number("third", dialled(client, 0x7F000001, port));
        state("after", client);
        call3(CALL_CLOSE, (word)client, 0, 0);

        client = (int)call3(CALL_SOCKET, 2, 1 | 04000, 0);
        number("first", dialled(client, 0x7F000001, port));
        number("unasked", dialled(client, 0x7F000001, port));
        number("unasked again", dialled(client, 0x7F000001, port));
        internet_asked("name", CALL_GETSOCKNAME, client, 16);
        state("unasked", client);
        setting("error", client, 4);
        call3(CALL_CLOSE, (word)client, 0, 0);

        client = (int)call3(CALL_SOCKET, 2, 1 | 04000, 0);
        number("first", dialled(client, 0x7F000001, port));
        number("send", said(client, "a", 1));
        heard("recv", client, 9, 0);
        setting("error", client, 4);
        number("connect", dialled(client, 0x7F000001, port));
        call3(CALL_CLOSE, (word)client, 0, 0);

        client = (int)call3(CALL_SOCKET, 2, 1 | 04000, 0);
        number("first", dialled(client, 0x7F000001, port));
        heard("recv", client, 9, 0);
        number("send", said(client, "a", 1));
        internet_asked("peer", CALL_GETPEERNAME, client, 16);
        number("listen", call3(CALL_LISTEN, (word)client, 1, 0));
        heard("recv again", client, 9, 0);
        number("send again", said(client, "a", 1));
        call3(CALL_CLOSE, (word)client, 0, 0);
    }
    call3(CALL_CLOSE, (word)server, 0, 0);

    // 列が一杯の間は途中のままで、受け付けると届く。
    server = (int)call3(CALL_SOCKET, 2, 1, 0);
    internet_bound("bound", server, 2, 0x7F000001, PORT(27916), 16);
    number("listen", call3(CALL_LISTEN, (word)server, 0, 0));
    int first = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("first", dialled(first, 0x7F000001, PORT(27916)));
    int second = (int)call3(CALL_SOCKET, 2, 1 | 04000, 0);
    number("second", dialled(second, 0x7F000001, PORT(27916)));
    pause_for(50);
    state("waiting", second);
    number("already", dialled(second, 0x7F000001, PORT(27916)));
    setting("error", second, 4);
    number("send", said(second, "a", 1));
    heard("recv", second, 9, 0);
    internet_asked("peer", CALL_GETPEERNAME, second, 16);
    int end = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    number("accepted", end > 0);
    pause_for(3000);
    state("arrived", second);
    number("done", dialled(second, 0x7F000001, PORT(27916)));
    number("again", dialled(second, 0x7F000001, PORT(27916)));
    int third = (int)call3(CALL_SOCKET, 2, 1 | 04000, 0);
    number("third", dialled(third, 0x7F000001, PORT(27916)));
    call3(CALL_CLOSE, (word)server, 0, 0);
    pause_for(3000);
    state("closed", third);
    setting("error", third, 4);
    number("aborted", dialled(third, 0x7F000001, PORT(27916)));
    call3(CALL_CLOSE, (word)first, 0, 0);
    call3(CALL_CLOSE, (word)end, 0, 0);
    call3(CALL_CLOSE, (word)second, 0, 0);
    call3(CALL_CLOSE, (word)third, 0, 0);

    // 相手が閉じた後の失敗は、`SO_ERROR` で一度だけ聞ける。
    server = (int)call3(CALL_SOCKET, 2, 1, 0);
    internet_bound("bound", server, 2, 0x7F000001, PORT(27917), 16);
    number("listen", call3(CALL_LISTEN, (word)server, 8, 0));
    for (int unread = 0; unread < 2; unread++) {
        int client = (int)call3(CALL_SOCKET, 2, 1, 0);
        number("connect", dialled(client, 0x7F000001, PORT(27917)));
        end = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
        number("send", said(client, "x", unread));
        call3(CALL_CLOSE, (word)end, 0, 0);
        setting("closed error", client, 4);
        number("send", said(client, "a", 1));
        state("sent", client);
        setting("error", client, 4);
        setting("error again", client, 4);
        state("taken", client);
        number("send", said(client, "a", 1));
        heard("recv", client, 9, 0);
        state("end", client);
        call3(CALL_CLOSE, (word)client, 0, 0);
    }
    for (int type = 1; type <= 2; type++) {
        int ends[2];
        call4(CALL_SOCKETPAIR, 1, type, 0, (word)ends);
        setting("kind", ends[0], 3);
        setting("domain", ends[0], 39);
        setting("protocol", ends[0], 38);
        said(ends[0], "a", 1);
        call3(CALL_CLOSE, (word)ends[1], 0, 0);
        setting("pair error", ends[0], 4);
        setting("pair error again", ends[0], 4);
        call3(CALL_CLOSE, (word)ends[0], 0, 0);
    }
    setting("not a socket", 1000, 4);
}

static void asking(const char *name, sword fd, int option, int asked, int length) {
    static int value;
    value = asked;
    number(name, six(CALL_SETSOCKOPT, (word)fd, 1, (word)option, (word)&value, (word)length, 0));
}

// port 27920 からの番地を持つソケット。固定の port は、kernel が選ぶ範囲 (32768 から) の外に置く。`reuse` なら使い回しを頼む。
static void rebound(const char *name, unsigned short port, int reuse) {
    sword fd = call3(CALL_SOCKET, 2, 1, 0);
    if (reuse) asking("reuse", fd, 2, 1, 4);
    internet_bound(name, fd, 2, 0x7F000001, port, 16);
    call3(CALL_CLOSE, (word)fd, 0, 0);
}

// 値か名前の並びの呼び出しの答えと、書かれたバイト。
static void replied(const char *name, sword length, const char *bytes) {
    number(name, length);
    if (length > 0 && bytes) put(bytes, (word)length), put("\n", 1);
}

// `system.posix_acl_*` の値 (版 2 と、種類・権限・番号の項目) を `value` に作り、長さを返す。
static word access_list(unsigned char *value, const unsigned short (*entries)[2], word count) {
    value[0] = 2, value[1] = 0, value[2] = 0, value[3] = 0;
    for (word i = 0; i < count; i++) {
        unsigned char *at = value + 4 + 8 * i;
        at[0] = (unsigned char)entries[i][0], at[1] = 0, at[2] = (unsigned char)entries[i][1], at[3] = 0;
        for (word byte = 4; byte < 8; byte++) at[byte] = 0xff;
    }
    return 4 + 8 * count;
}

static sword mode_of(sword fd) {
    static unsigned char status[256];
    call5(CALL_STATX, (word)fd, (word) "", 0x1000, 0x7ff, (word)status);
    return *(unsigned short *)(status + 28);
}

static void access_lists(sword fd, const char *file, const char *link, const char *directory) {
    static unsigned char value[64], back[64];
    static const unsigned short narrow[][2] = {{1, 6}, {4, 4}, {0x20, 0}}, missing[][2] = {{1, 6}, {4, 4}}, beyond[][2] = {{1, 8}, {4, 4}, {0x20, 0}};
    word length = access_list(value, narrow, 3);
    number("set access list", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_access", (word)value, length, 1));
    number("mode after", mode_of(fd));
    replied("no list after", call4(CALL_GETXATTR, (word)file, (word) "system.posix_acl_access", (word)back, sizeof back), 0);
    number("fset access list", call5(CALL_FSETXATTR, (word)fd, (word) "system.posix_acl_access", (word)value, length, 0));
    number("cut value", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_access", (word)value, 7, 0));
    number("tiny value", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_access", (word)value, 2, 0));
    number("empty value", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_access", (word)value, 4, 0));
    value[0] = 1;
    number("old version", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_access", (word)value, length, 0));
    number("no other", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_access", (word)value, access_list(value, missing, 2), 0));
    number("beyond rights", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_access", (word)value, access_list(value, beyond, 3), 0));
    length = access_list(value, narrow, 3);
    number("default on file", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_default", (word)value, length, 0));
    number("empty default on file", call5(CALL_SETXATTR, (word)file, (word) "system.posix_acl_default", (word)value, 4, 0));
    number("on link", call5(CALL_LSETXATTR, (word)link, (word) "system.posix_acl_access", (word)value, length, 0));
    number("foreign", call5(CALL_SETXATTR, (word) "/", (word) "system.posix_acl_access", (word)value, length, 0));
    number("directory access list", call5(CALL_SETXATTR, (word)directory, (word) "system.posix_acl_access", (word)value, length, 0));
}

static void attributes(void) {
    static char room[512], long_name[300];
    static const char file[] = "attributed", link[] = "attributed-link", other[] = "attributed-twin", directory[] = "attributed-dir";
    for (word i = 0; i < 260; i++) long_name[i] = 'a';
    long_name[0] = 'u', long_name[1] = 's', long_name[2] = 'e', long_name[3] = 'r', long_name[4] = '.';
    call3(CALL_UNLINKAT, (word)-100, (word)file, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)link, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)other, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)directory, 0x200);
    sword fd = call4(CALL_OPENAT, (word)-100, (word)file, 0100 | 2, 0600);
    number("made", fd >= 0);
    number("linked", call3(CALL_SYMLINKAT, (word)file, (word)-100, (word)link));
    replied("empty list", call3(CALL_LISTXATTR, (word)file, (word)room, sizeof room), 0);
    replied("missing", call4(CALL_GETXATTR, (word)file, (word) "user.a", (word)room, sizeof room), 0);
    number("set", call5(CALL_SETXATTR, (word)file, (word) "user.a", (word) "hello", 5, 0));
    replied("length", call4(CALL_GETXATTR, (word)file, (word) "user.a", 0, 0), 0);
    replied("short", call4(CALL_GETXATTR, (word)file, (word) "user.a", (word)room, 3), 0);
    replied("value", call4(CALL_GETXATTR, (word)file, (word) "user.a", (word)room, sizeof room), room);
    number("bad place", call4(CALL_GETXATTR, (word)file, (word) "user.a", 1, 16));
    replied("list length", call3(CALL_LISTXATTR, (word)file, 0, 0), 0);
    replied("short list", call3(CALL_LISTXATTR, (word)file, (word)room, 3), 0);
    replied("list", call3(CALL_LISTXATTR, (word)file, (word)room, sizeof room), room);
    number("create again", call5(CALL_SETXATTR, (word)file, (word) "user.a", (word) "x", 1, 1));
    number("replace missing", call5(CALL_SETXATTR, (word)file, (word) "user.b", (word) "x", 1, 2));
    number("replace", call5(CALL_SETXATTR, (word)file, (word) "user.a", (word) "again", 5, 2));
    number("unknown flag", call5(CALL_SETXATTR, (word)file, (word) "user.a", (word) "x", 1, 4));
    number("no name", call5(CALL_SETXATTR, (word)file, (word) "", (word) "x", 1, 0));
    number("long name", call5(CALL_SETXATTR, (word)file, (word)long_name, (word) "x", 1, 0));
    number("too big", call5(CALL_SETXATTR, (word)file, (word) "user.a", (word) "x", 65537, 0));
    number("bad value", call5(CALL_SETXATTR, (word)file, (word) "user.a", 1, 4, 0));
    number("bare", call5(CALL_SETXATTR, (word)file, (word) "user.", (word) "x", 1, 0));
    replied("bare value", call4(CALL_GETXATTR, (word)file, (word) "user.", (word)room, sizeof room), 0);
    static const char *const others[] = {"other.a", "trusted.a", "security.a"};
    for (word i = 0; i < 3; i++) {
        number("set other", call5(CALL_SETXATTR, (word)file, (word)others[i], (word) "x", 1, 0));
        replied("get other", call4(CALL_GETXATTR, (word)file, (word)others[i], (word)room, sizeof room), 0);
    }
    replied("no list", call4(CALL_GETXATTR, (word)file, (word) "system.posix_acl_access", (word)room, sizeof room), 0);
    number("drop no list", call3(CALL_REMOVEXATTR, (word)file, (word) "system.posix_acl_access", 0));
    replied("through link", call4(CALL_GETXATTR, (word)link, (word) "user.a", (word)room, sizeof room), room);
    replied("of link", call4(CALL_LGETXATTR, (word)link, (word) "user.a", (word)room, sizeof room), 0);
    number("set link", call5(CALL_LSETXATTR, (word)link, (word) "user.a", (word) "x", 1, 0));
    replied("link list", call3(CALL_LLISTXATTR, (word)link, (word)room, sizeof room), 0);
    number("twin", call5(CALL_LINKAT, (word)-100, (word)file, (word)-100, (word)other, 0));
    replied("twin value", call4(CALL_GETXATTR, (word)other, (word) "user.a", (word)room, sizeof room), room);
    number("read only", call3(CALL_FCHMOD, (word)fd, 0400, 0));
    number("set read only", call5(CALL_SETXATTR, (word)file, (word) "user.a", (word) "x", 1, 0));
    number("remove read only", call3(CALL_REMOVEXATTR, (word)file, (word) "user.a", 0));
    number("write only", call3(CALL_FCHMOD, (word)fd, 0200, 0));
    replied("get write only", call4(CALL_GETXATTR, (word)file, (word) "user.a", (word)room, sizeof room), 0);
    replied("list write only", call3(CALL_LISTXATTR, (word)file, (word)room, sizeof room), room);
    number("usual", call3(CALL_FCHMOD, (word)fd, 0600, 0));
    number("fset", call5(CALL_FSETXATTR, (word)fd, (word) "user.a", (word) "by fd", 5, 0));
    replied("fget", call4(CALL_FGETXATTR, (word)fd, (word) "user.a", (word)room, sizeof room), room);
    replied("flist", call3(CALL_FLISTXATTR, (word)fd, (word)room, sizeof room), room);
    number("fremove", call3(CALL_FREMOVEXATTR, (word)fd, (word) "user.a", 0));
    number("fremove again", call3(CALL_FREMOVEXATTR, (word)fd, (word) "user.a", 0));
    number("closed", call4(CALL_FGETXATTR, 1000, (word) "user.a", (word)room, sizeof room));
    number("no file", call4(CALL_GETXATTR, (word) "attributed-none", (word) "user.a", (word)room, sizeof room));
    number("directory", call3(CALL_MKDIRAT, (word)-100, (word)directory, 0700));
    number("set directory", call5(CALL_SETXATTR, (word)directory, (word) "user.d", (word) "d", 1, 0));
    replied("directory list", call3(CALL_LISTXATTR, (word)directory, (word)room, sizeof room), room);
    replied("process", call4(CALL_GETXATTR, (word) "/proc/self/stat", (word) "user.a", (word)room, sizeof room), 0);
    replied("process list", call3(CALL_LISTXATTR, (word) "/proc/self/stat", (word)room, sizeof room), 0);
    number("set process", call5(CALL_SETXATTR, (word) "/proc/self/stat", (word) "user.a", (word) "x", 1, 0));
    replied("device", call4(CALL_GETXATTR, (word) "/dev/null", (word) "user.a", (word)room, sizeof room), 0);
    number("set device", call5(CALL_SETXATTR, (word) "/dev/null", (word) "user.a", (word) "x", 1, 0));
    access_lists(fd, file, link, directory);
    call3(CALL_UNLINKAT, (word)-100, (word)file, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)link, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)other, 0);
    call3(CALL_UNLINKAT, (word)-100, (word)directory, 0x200);
}

// 番地の使い回しと、先に閉じた側に残る port。
static sword advised(int fd, sword length, word advice) {
#ifndef __i386__
    return call4(CALL_FADVISE, (word)fd, 0, (word)length, advice);
#else
    return call5(CALL_FADVISE, (word)fd, 0, 0, (word)length, advice);
#endif
}

// 写した長さと、位置を渡したなら進んだ先。
static void copied(const char *name, int from, long long *from_at, int to, long long *to_at, word length, word flags) {
    number(name, six(CALL_COPY_RANGE, (word)from, (word)from_at, (word)to, (word)to_at, length, flags));
    if (from_at) number("from at", (sword)*from_at);
    if (to_at) number("to at", (sword)*to_at);
}

static void advices(void) {
    static char room[64];
    static long long from_at, to_at;
    static int ends[2];
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "copy-from", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "copy-to", 0);
    number("yield", call3(CALL_YIELD, 0, 0, 0));
    int from = (int)call4(CALL_OPENAT, (word)-100, (word) "copy-from", 0100 | 2, 0600);
    int to = (int)call4(CALL_OPENAT, (word)-100, (word) "copy-to", 0100 | 2, 0600);
    number("written", call3(CALL_WRITE, (word)from, (word) "abcdefgh", 8));
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("advise", advised(from, 8, 2));
    number("advise all", advised(from, 0, 4));
    number("unknown advice", advised(from, 0, 6));
    number("advise pipe", advised(ends[0], 0, 0));
    number("advise closed", advised(1000, 0, 0));
#ifdef __i386__
    number("advise wide", six(CALL_FADVISE_WIDE, (word)from, 0, 0, 8, 0, 3));
    number("advise wide negative", six(CALL_FADVISE_WIDE, (word)from, 0, 0, 0, 0xFFFFFFFF, 0));
#endif
    number("rewound", call3(CALL_LSEEK, (word)from, 0, 0));
    copied("some", from, 0, to, 0, 3, 0);
    copied("rest", from, 0, to, 0, 100, 0);
    copied("end", from, 0, to, 0, 100, 0);
    number("from position", call3(CALL_LSEEK, (word)from, 0, 1));
    number("to position", call3(CALL_LSEEK, (word)to, 0, 1));
    from_at = 2, to_at = 20;
    copied("placed", from, &from_at, to, &to_at, 4, 0);
    number("unmoved", call3(CALL_LSEEK, (word)to, 0, 1));
    from_at = 0, to_at = 2;
    copied("overlap", from, &from_at, from, &to_at, 4, 0);
    from_at = 0, to_at = 8;
    copied("within", from, &from_at, from, &to_at, 4, 0);
    from_at = -1;
    copied("negative", from, &from_at, to, 0, 1, 0);
    copied("flags", from, 0, to, 0, 1, 1);
    copied("bad place", from, (long long *)0, to, (long long *)0, 0, 0);
    number("bad offset", six(CALL_COPY_RANGE, (word)from, 1, (word)to, 0, 1, 0));
    copied("to pipe", from, 0, ends[1], 0, 1, 0);
    int directory = (int)call4(CALL_OPENAT, (word)-100, (word) ".", 0, 0);
    copied("directory", directory, 0, to, 0, 1, 0);
    int reading = (int)call4(CALL_OPENAT, (word)-100, (word) "copy-to", 0, 0);
    copied("read only", from, 0, reading, 0, 1, 0);
    int appending = (int)call4(CALL_OPENAT, (word)-100, (word) "copy-to", 1 | 02000, 0);
    copied("appending", from, 0, appending, 0, 1, 0);
    copied("closed", 1000, 0, to, 0, 1, 0);
    enum { CLONE = 0x40049409, CLONE_RANGE = 0x4020940D };
    number("clone", call3(CALL_IOCTL, (word)to, CLONE, (word)from));
    number("clone closed", call3(CALL_IOCTL, (word)to, CLONE, 1000));
    number("clone into closed", call3(CALL_IOCTL, 1000, CLONE, (word)from));
    number("clone directory", call3(CALL_IOCTL, (word)to, CLONE, (word)directory));
    number("clone pipe", call3(CALL_IOCTL, (word)to, CLONE, (word)ends[0]));
    number("clone to pipe", call3(CALL_IOCTL, (word)ends[1], CLONE, (word)from));
    number("clone read only", call3(CALL_IOCTL, (word)reading, CLONE, (word)from));
    number("clone appending", call3(CALL_IOCTL, (word)appending, CLONE, (word)from));
    number("clone write only", call3(CALL_IOCTL, (word)to, CLONE, (word)appending));
    number("clone range bad", call3(CALL_IOCTL, (word)to, CLONE_RANGE, 1));
    static long long range[4];
    range[0] = from;
    number("clone range", call3(CALL_IOCTL, (word)to, CLONE_RANGE, (word)range));
    range[0] = 1000;
    number("clone range closed", call3(CALL_IOCTL, (word)to, CLONE_RANGE, (word)range));
    sword length = call4(CALL_PREAD, (word)reading, (word)room, sizeof room, 0);
    number("length", length);
    for (sword at = 0; at < length; at++) number("byte", room[at]);
    call3(CALL_UNLINKAT, (word)-100, (word) "copy-from", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "copy-to", 0);
}

// 4 ページずつ使う。
static word pages(word count, word prot, word flags) { return (word)six(CALL_MMAP, 0, count * 4096, prot, flags, (word)-1, 0); }

static sword remapped(word at, word length, word wanted, word flags, word to) { return call5(CALL_MREMAP, at, length, wanted, flags, to); }

static void unmapped(word at, word count) { call3(CALL_MUNMAP, at, count * 4096, 0); }

static void memories(void) {
    enum { ADVICE_DONTNEED = 4, ADVICE_FREE = 8, PRIVATE = 2, SHARED = 1, ANONYMOUS = 0x20 };
    word base = pages(4, 3, PRIVATE | ANONYMOUS);
    volatile char *own = (volatile char *)base;
    for (word page = 0; page < 4; page++) own[page * 4096] = (char)('a' + page);
    number("discard", call3(CALL_MADVISE, base + 4096, 100, ADVICE_DONTNEED));
    for (word page = 0; page < 4; page++) number("kept", own[page * 4096]);
    number("free", call3(CALL_MADVISE, base, 4096, ADVICE_FREE));
    number("normal", call3(CALL_MADVISE, base, 8192, 0));
    number("unknown", call3(CALL_MADVISE, base, 4096, 77));
    number("unaligned", call3(CALL_MADVISE, base + 1, 4096, 0));
    number("empty", call3(CALL_MADVISE, base, 0, ADVICE_DONTNEED));
    number("wrapping", call3(CALL_MADVISE, base, (word)-1, ADVICE_DONTNEED));
    unmapped(base + 8192, 1);
    number("hole", call3(CALL_MADVISE, base + 4096, 3 * 4096, ADVICE_DONTNEED));
    number("after hole", own[3 * 4096]);
    word shared = pages(1, 3, SHARED | ANONYMOUS);
    *(volatile char *)shared = 'S';
    number("discard shared", call3(CALL_MADVISE, shared, 4096, ADVICE_DONTNEED));
    number("shared kept", *(volatile char *)shared);
    number("free shared", call3(CALL_MADVISE, shared, 4096, ADVICE_FREE));

    number("sync", call3(CALL_MSYNC, base, 8192, 4));
    number("sync none", call3(CALL_MSYNC, shared, 4096, 0));
    number("sync both", call3(CALL_MSYNC, base, 4096, 5));
    number("sync unknown", call3(CALL_MSYNC, base, 4096, 8));
    number("sync unaligned", call3(CALL_MSYNC, base + 1, 4096, 1));
    number("sync hole", call3(CALL_MSYNC, base, 4 * 4096, 1));

    // 6 ページ取り、後ろの 2 ページを空ける。
    word room = pages(6, 3, PRIVATE | ANONYMOUS);
    volatile char *kept = (volatile char *)room;
    *kept = 'r';
    kept[4096] = 's';
    unmapped(room + 4 * 4096, 2);
    number("shrink", remapped(room, 4 * 4096, 3 * 4096, 0, 0) == (sword)room);
    number("grow in place", remapped(room, 3 * 4096, 6 * 4096, 0, 0) == (sword)room);
    number("grown", kept[5 * 4096] + kept[0]);
    // 半分に分けると、前は後ろがあるので伸ばせない。
    call3(CALL_MPROTECT, room + 3 * 4096, 3 * 4096, 1);
    number("blocked", remapped(room, 3 * 4096, 4 * 4096, 0, 0));
    number("spanning", remapped(room, 6 * 4096, 8 * 4096, 1, 0));
    sword moved = remapped(room, 3 * 4096, 4 * 4096, 1, 0);
    number("moved", (word)moved < (word)-4095 && moved != (sword)room);
    number("moved content", ((volatile char *)moved)[0] + ((volatile char *)moved)[4096]);
    number("old gone", call3(CALL_MSYNC, room, 4096, 1));
    word target = pages(3, 3, PRIVATE | ANONYMOUS);
    call3(CALL_MPROTECT, (word)moved, 4 * 4096, 0);
    number("fixed", remapped((word)moved, 4 * 4096, 2 * 4096, 3, target) == (sword)target);
    call3(CALL_MPROTECT, target, 4096, 1);
    number("fixed content", *(volatile char *)target);
    number("old tail gone", call3(CALL_MSYNC, (word)moved + 3 * 4096, 4096, 1));
    number("fixed overlap", remapped(target, 8192, 8192, 3, target + 4096));
    number("fixed alone", remapped(target, 4096, 4096, 2, target));
    number("unknown flag", remapped(target, 4096, 4096, 8, 0));
    number("remap unaligned", remapped(target + 1, 4096, 4096, 1, 0));
    number("to nothing", remapped(target, 4096, 0, 1, 0));
    number("from nothing", remapped(target, 0, 4096, 1, 0));
    unmapped(target, 3);
    number("unmapped", remapped(target, 4096, 8192, 1, 0));
}

#if defined(__i386__) || defined(__x86_64__)
struct epoll_record { unsigned events; unsigned long long data; } __attribute__((packed));
#else
struct epoll_record { unsigned events; unsigned long long data; };
#endif

enum { POLL_IN = 1, POLL_OUT = 4, POLL_ERR = 8, POLL_HUP = 16, ONE_SHOT = 1 << 30, EDGE = 1u << 31 };

static sword watched(int poll, int operation, int fd, unsigned events, unsigned long long data) {
    static struct epoll_record record;
    record.events = events;
    record.data = data;
    return call4(CALL_EPOLL_CTL, (word)poll, (word)operation, (word)fd, (word)&record);
}

static void harvested(const char *name, int poll, int most, int timeout) {
    static struct epoll_record records[8];
    sword count = six(CALL_EPOLL_PWAIT, (word)poll, (word)records, (word)most, (word)timeout, 0, 8);
    number(name, count);
    for (sword at = 0; at < count; at++) {
        number(" data", (sword)records[at].data);
        number(" events", records[at].events);
    }
}

static void event_polls(void) {
    static int first[2], second[2], full[2];
    static char room[4096];
    static long long one = 1, taken;
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int poll = (int)call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    number("created", poll > 2);
    number("unknown flag", call3(CALL_EPOLL_CREATE1, 1, 0, 0));
#ifndef __aarch64__
    number("old zero", call3(CALL_EPOLL_CREATE, 0, 0, 0));
    int old = (int)call3(CALL_EPOLL_CREATE, 8, 0, 0);
    number("old", old > poll);
    number("old wait", call4(CALL_EPOLL_WAIT, (word)old, (word)room, 4, 0));
#endif
    call3(CALL_PIPE, (word)first, 0, 0);
    call3(CALL_PIPE, (word)second, 0, 0);
    int file = (int)call4(CALL_OPENAT, (word)-100, (word) ".", 0, 0);
    number("add", watched(poll, 1, first[0], POLL_IN, 10));
    number("add again", watched(poll, 1, first[0], POLL_IN, 10));
    number("modify missing", watched(poll, 3, second[0], POLL_IN, 20));
    number("delete missing", watched(poll, 2, second[0], 0, 0));
    number("unknown operation", watched(poll, 9, second[0], 0, 0));
    number("directory", watched(poll, 1, file, POLL_IN, 0));
    number("itself", watched(poll, 1, poll, POLL_IN, 0));
    number("not a poll", watched(first[0], 1, second[0], POLL_IN, 0));
    number("closed", watched(poll, 1, 1000, POLL_IN, 0));
    number("closed poll", watched(1000, 1, first[0], POLL_IN, 0));
    number("bad event", call4(CALL_EPOLL_CTL, (word)poll, 1, (word)second[0], 1));
    number("none wanted", six(CALL_EPOLL_PWAIT, (word)poll, (word)room, 0, 0, 0, 8));
    number("bad mask size", six(CALL_EPOLL_PWAIT, (word)poll, (word)room, 1, 0, (word)room, 4));
    number("wait on pipe", six(CALL_EPOLL_PWAIT, (word)first[0], (word)room, 1, 0, 0, 8));
    number("add second", watched(poll, 1, second[0], POLL_IN, 20));
    harvested("nothing", poll, 8, 0);
    harvested("slept", poll, 8, 20);
    call3(CALL_WRITE, (word)second[1], (word) "b", 1);
    call3(CALL_WRITE, (word)first[1], (word) "a", 1);
    harvested("in order", poll, 8, -1);
    harvested("one", poll, 1, 0);
    harvested("next", poll, 1, 0);
    harvested("again", poll, 8, 0);
    number("bad buffer", six(CALL_EPOLL_PWAIT, (word)poll, 1, 8, 0, 0, 8));
    number("delete", watched(poll, 2, second[0], 0, 0));
    harvested("left", poll, 8, 0);
    call3(CALL_READ, (word)first[0], (word)room, sizeof room);
    harvested("drained", poll, 8, 0);

    number("edge", watched(poll, 3, first[0], POLL_IN | EDGE, 11));
    harvested("edge empty", poll, 8, 0);
    call3(CALL_WRITE, (word)first[1], (word) "a", 1);
    harvested("edge written", poll, 8, 0);
    harvested("edge told", poll, 8, 0);
    call3(CALL_WRITE, (word)first[1], (word) "a", 1);
    harvested("edge more", poll, 8, 0);
    number("edge rearm", watched(poll, 3, first[0], POLL_IN | EDGE, 12));
    harvested("edge rearmed", poll, 8, 0);

    number("shot", watched(poll, 3, first[0], POLL_IN | ONE_SHOT, 13));
    harvested("shot", poll, 8, 0);
    call3(CALL_WRITE, (word)first[1], (word) "a", 1);
    harvested("spent", poll, 8, 0);
    number("shot again", watched(poll, 3, first[0], POLL_IN | ONE_SHOT, 14));
    harvested("armed", poll, 8, 0);

    // 同じパイプの二つの記述子は、後から足した物が先。
    int copy = (int)call3(CALL_DUP3, (word)first[0], 100, 0);
    watched(poll, 3, first[0], POLL_IN | EDGE, 15);
    watched(poll, 1, copy, POLL_IN | EDGE, 16);
    harvested("twins", poll, 8, 0);
    call3(CALL_WRITE, (word)first[1], (word) "a", 1);
    harvested("twins woken", poll, 8, 0);
    call3(CALL_CLOSE, (word)copy, 0, 0);
    call3(CALL_WRITE, (word)first[1], (word) "a", 1);
    harvested("one closed", poll, 8, 0);
    call3(CALL_CLOSE, (word)first[1], 0, 0);
    harvested("writer gone", poll, 8, 0);
    call3(CALL_CLOSE, (word)first[0], 0, 0);
    harvested("all closed", poll, 8, 0);

    // 書く側は、一杯のパイプが空くまで起きない。
    call3(CALL_PIPE, (word)full, 0, 0);
    watched(poll, 1, full[1], POLL_OUT | EDGE, 30);
    harvested("writable", poll, 8, 0);
    for (int at = 0; at < 16; at++) call3(CALL_WRITE, (word)full[1], (word)room, sizeof room);
    harvested("full", poll, 8, 0);
    call3(CALL_READ, (word)full[0], (word)room, 100);
    harvested("a little read", poll, 8, 0);
    call3(CALL_READ, (word)full[0], (word)room, sizeof room);
    harvested("a page read", poll, 8, 0);
    call3(CALL_READ, (word)full[0], (word)room, sizeof room);
    harvested("more read", poll, 8, 0);
    call3(CALL_CLOSE, (word)full[0], 0, 0);
    harvested("reader gone", poll, 8, 0);
    watched(poll, 2, full[1], 0, 0);

    int counter = (int)call3(CALL_EVENTFD, 0, 0, 0);
    watched(poll, 1, counter, POLL_IN | POLL_OUT | EDGE, 40);
    harvested("counter", poll, 8, 0);
    call3(CALL_WRITE, (word)counter, (word)&one, 8);
    harvested("counted", poll, 8, 0);
    call3(CALL_READ, (word)counter, (word)&taken, 8);
    harvested("taken", poll, 8, 0);

    number("readable", readable(poll, 0));
    number("read poll", call3(CALL_READ, (word)poll, (word)room, 1));
    number("write poll", call3(CALL_WRITE, (word)poll, (word)room, 1));
    number("seek poll", call3(CALL_LSEEK, (word)poll, 0, 0));

    // 他のプロセスが書くまで待つ。
    call3(CALL_PIPE, (word)second, 0, 0);
    watched(poll, 1, second[0], POLL_IN, 50);
    sword child = fork_process();
    if (child == 0) {
        pause_for(20);
        call3(CALL_WRITE, (word)second[1], (word) "c", 1);
        leave(0);
    }
    harvested("from the child", poll, 8, -1);
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
}

// AF_UNIX のソケットの組と待ち受けを epoll で見張る。
static void socket_events(void) {
    static char room[4096];
    static struct local_name at = {1, {0, 'e', 'p'}};
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int poll = (int)call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    int ends[2], more[2], datagrams[2];
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)ends);
    number("add", watched(poll, 1, ends[0], POLL_IN, 10));
    harvested("nothing", poll, 8, 0);
    call3(SYS_write, (word)ends[1], (word) "a", 1);
    harvested("written", poll, 8, -1);
    harvested("still", poll, 8, 0);
    call3(CALL_READ, (word)ends[0], (word)room, sizeof room);
    harvested("drained", poll, 8, 0);

    watched(poll, 3, ends[0], POLL_IN | POLL_OUT | EDGE, 11);
    harvested("edge", poll, 8, 0);
    harvested("edge told", poll, 8, 0);
    call3(SYS_write, (word)ends[1], (word) "a", 1);
    harvested("edge written", poll, 8, 0);
    call3(SYS_write, (word)ends[0], (word) "b", 1);
    harvested("edge sent", poll, 8, 0);
    call3(CALL_READ, (word)ends[1], (word)room, sizeof room);
    harvested("edge peer read", poll, 8, 0);
    call3(CALL_SHUTDOWN, (word)ends[1], 1, 0);
    harvested("edge write shut", poll, 8, 0);
    call3(CALL_CLOSE, (word)ends[1], 0, 0);
    harvested("edge closed", poll, 8, 0);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    harvested("all closed", poll, 8, 0);

    call4(CALL_SOCKETPAIR, 1, 2, 0, (word)datagrams);
    watched(poll, 1, datagrams[0], POLL_IN, 20);
    harvested("datagram nothing", poll, 8, 0);
    call3(SYS_write, (word)datagrams[1], (word) "a", 1);
    harvested("datagram", poll, 8, -1);
    call3(CALL_READ, (word)datagrams[0], (word)room, sizeof room);
    harvested("datagram read", poll, 8, 0);
    watched(poll, 2, datagrams[0], 0, 0);

    int server = (int)call3(CALL_SOCKET, 1, 1, 0);
    number("bound", call3(CALL_BIND, (word)server, (word)&at, 6));
    number("listening", call3(CALL_LISTEN, (word)server, 4, 0));
    watched(poll, 1, server, POLL_IN | EDGE, 30);
    harvested("no client", poll, 8, 0);
    int client = (int)call3(CALL_SOCKET, 1, 1, 0);
    number("connected", call3(CALL_CONNECT, (word)client, (word)&at, 6));
    harvested("client", poll, 8, -1);
    int accepted = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    number("accepted", accepted > 0);
    watched(poll, 1, accepted, POLL_IN, 31);
    call3(SYS_write, (word)client, (word) "c", 1);
    harvested("from the client", poll, 8, -1);

    // 他のプロセスが書くまで待つ。
    call4(CALL_SOCKETPAIR, 1, 1, 0, (word)more);
    watched(poll, 2, accepted, 0, 0);
    watched(poll, 1, more[0], POLL_IN, 50);
    sword child = fork_process();
    if (child == 0) {
        pause_for(20);
        call3(SYS_write, (word)more[1], (word) "c", 1);
        leave(0);
    }
    harvested("from the child", poll, 8, -1);
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
}

// AF_INET のソケットを epoll で見張る。
static void inet_events(void) {
    static char room[4096];
    static const unsigned char at[16] = {2, 0, 0x6d, 0x42, 127, 0, 0, 1};
    static const unsigned char far[16] = {2, 0, 0x6d, 0x43, 127, 0, 0, 1};
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int poll = (int)call3(CALL_EPOLL_CREATE1, 0, 0, 0);

    int server = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("bound", call3(CALL_BIND, (word)server, (word)at, 16));
    number("listening", call3(CALL_LISTEN, (word)server, 4, 0));
    number("add", watched(poll, 1, server, POLL_IN | EDGE, 10));
    harvested("no client", poll, 8, 0);
    int client = (int)call3(CALL_SOCKET, 2, 1, 0);
    watched(poll, 1, client, POLL_IN | POLL_OUT | EDGE, 11);
    harvested("unconnected", poll, 8, 0);
    number("connected", call3(CALL_CONNECT, (word)client, (word)at, 16));
    harvested("client", poll, 8, -1);
    int accepted = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    number("accepted", accepted > 0);
    watched(poll, 1, accepted, POLL_IN | EDGE, 12);
    harvested("accepted", poll, 8, 0);
    call3(SYS_write, (word)client, (word) "abc", 3);
    harvested("written", poll, 8, -1);
    harvested("told", poll, 8, 0);
    call3(CALL_READ, (word)accepted, (word)room, sizeof room);
    harvested("peer read", poll, 8, 0);
    call3(SYS_write, (word)accepted, (word) "b", 1);
    harvested("answered", poll, 8, -1);
    call3(CALL_SHUTDOWN, (word)accepted, 1, 0);
    harvested("write shut", poll, 8, -1);
    call3(CALL_CLOSE, (word)accepted, 0, 0);
    harvested("closed", poll, 8, 0);
    call3(CALL_CLOSE, (word)client, 0, 0);
    call3(CALL_CLOSE, (word)server, 0, 0);
    harvested("all closed", poll, 8, 0);

    // 待ち受けの無い所へのつなぎ。
    int refused = (int)call3(CALL_SOCKET, 2, 1 | 04000, 0);
    watched(poll, 1, refused, POLL_IN | POLL_OUT | EDGE, 20);
    harvested("before", poll, 8, 0);
    number("refused", call3(CALL_CONNECT, (word)refused, (word)far, 16));
    harvested("told refused", poll, 8, -1);
    call3(CALL_CLOSE, (word)refused, 0, 0);

    int in = (int)call3(CALL_SOCKET, 2, 2, 0), out = (int)call3(CALL_SOCKET, 2, 2, 0);
    number("datagram bound", call3(CALL_BIND, (word)in, (word)at, 16));
    watched(poll, 1, in, POLL_IN, 30);
    watched(poll, 1, out, POLL_OUT | EDGE, 31);
    harvested("datagram nothing", poll, 8, 0);
    six(CALL_SENDTO, (word)out, (word) "a", 1, 0, (word)at, 16);
    harvested("datagram", poll, 8, -1);
    harvested("datagram still", poll, 8, 0);
    call3(CALL_READ, (word)in, (word)room, sizeof room);
    harvested("datagram read", poll, 8, 0);
    watched(poll, 2, in, 0, 0);
    watched(poll, 2, out, 0, 0);

    // 他のプロセスが送るまで待つ。
    watched(poll, 1, in, POLL_IN, 50);
    sword child = fork_process();
    if (child == 0) {
        pause_for(20);
        six(CALL_SENDTO, (word)out, (word) "c", 1, 0, (word)at, 16);
        leave(0);
    }
    harvested("from the child", poll, 8, -1);
    call4(CALL_WAIT4, (word)child, 0, 0, 0);
}

// 標準入力と標準出力を epoll で見張る。
static void watched_input(void) {
    static char room[64];
    int poll = (int)call3(CALL_EPOLL_CREATE1, 0, 0, 0);
    number("add", watched(poll, 1, 0, POLL_IN, 60));
    harvested("early", poll, 8, 0);
    harvested("arrived", poll, 8, -1);
    harvested("still", poll, 8, 0);
    number("read", call3(CALL_READ, 0, (word)room, sizeof room));
    harvested("drained", poll, 8, 0);
    watched(poll, 3, 0, POLL_IN | EDGE, 61);
    harvested("edge", poll, 8, -1);
    harvested("edge told", poll, 8, 0);
    number("read", call3(CALL_READ, 0, (word)room, sizeof room));
    harvested("closed", poll, 8, -1);
    watched(poll, 2, 0, 0, 0);
    number("output", watched(poll, 1, 1, POLL_OUT, 62));
    harvested("writable", poll, 8, 0);
    watched(poll, 2, 1, 0, 0);
}

static void internet_reuse(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int first = (int)call3(CALL_SOCKET, 2, 1, 0), second = (int)call3(CALL_SOCKET, 2, 1, 0);
    setting("unset", first, 2);
    asking("short", first, 2, 1, 1);
    asking("negative", first, 2, 1, -1);
    asking("error", first, 4, 1, 4);
    asking("kind", first, 3, 1, 4);
    number("bad address", six(CALL_SETSOCKOPT, (word)first, 1, 2, 1, 4, 0));
    asking("two", first, 2, 2, 4);
    setting("set", first, 2);
    asking("zero", first, 2, 0, 4);
    setting("cleared", first, 2);
    asking("not a socket", 1000, 2, 1, 4);
    setting("keep unset", first, 9);
    asking("keep short", first, 9, 1, 1);
    asking("keep", first, 9, 2, 4);
    setting("keep set", first, 9);
    asking("keep zero", first, 9, 0, 4);
    setting("keep cleared", first, 9);
    asking("set", first, 2, 1, 4);
    internet_bound("bound", first, 2, 0x7F000001, PORT(27920), 16);
    internet_bound("without", second, 2, 0x7F000001, PORT(27920), 16);
    asking("set", second, 2, 1, 4);
    internet_bound("shared", second, 2, 0x7F000001, PORT(27920), 16);
    number("listen", call3(CALL_LISTEN, (word)first, 8, 0));
    number("second listen", call3(CALL_LISTEN, (word)second, 8, 0));
    rebound("while listening", PORT(27920), 1);
    call3(CALL_CLOSE, (word)first, 0, 0);
    call3(CALL_CLOSE, (word)second, 0, 0);
    // (閉じる順番と読み残しで、番地と port が残るかが決まる)
    for (int how = 0; how < 8; how++) {
        unsigned short port = (unsigned short)(PORT(27921) + how);
        int reuse = how == 2 || how == 3;
        int server = (int)call3(CALL_SOCKET, 2, 1, 0);
        if (reuse) asking("reuse", server, 2, 1, 4);
        if (how == 3 || how == 4) asking("keep server", server, 9, 1, 4);
        internet_bound("server", server, 2, 0x7F000001, port, 16);
        number("listen", call3(CALL_LISTEN, (word)server, 1, 0));
        int client = (int)call3(CALL_SOCKET, 2, 1, 0);
        // client の port も決める。kernel の選ぶ port は、他の接続の TIME_WAIT と重なり、後で取り直せないことがある。
        internet_bound("client bound", client, 2, 0x7F000001, (unsigned short)(PORT(27940) + how), 16);
        number("connect", dialled(client, 0x7F000001, port));
        int end = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
        setting("inherited", end, 2);
        setting("inherited keep", end, 9);
        static struct internet_name mine;
        static int length;
        length = sizeof mine;
        call3(CALL_GETSOCKNAME, (word)client, (word)&mine, (word)&length);
        unsigned short chosen = swapped(mine.port);
        int client_first = how == 1 || how == 3 || how == 6;
        if (how == 4) number("send", said(client, "x", 1));
        if (how == 6) number("shut", call3(CALL_SHUTDOWN, (word)client, 1, 0));
        if (how == 7) number("shut", call3(CALL_SHUTDOWN, (word)end, 1, 0));
        call3(CALL_CLOSE, (word)(client_first ? client : end), 0, 0);
        if (how == 5) number("answered", said(client, "x", 1));
        if (how != 2) call3(CALL_CLOSE, (word)(client_first ? end : client), 0, 0);
        call3(CALL_CLOSE, (word)server, 0, 0);
        rebound("server port", port, reuse);
        rebound("client port", chosen, reuse);
        if (how == 2) call3(CALL_CLOSE, (word)client, 0, 0);
    }
}

static void from_of(const char *name, sword fd, word room, int flags) {
    static char buffer[64];
    static struct internet_name from;
    static int length;
    for (word i = 0; i < sizeof from; i++) ((unsigned char *)&from)[i] = 0x23;
    length = sizeof from;
    sword got = six(CALL_RECVFROM, (word)fd, (word)buffer, room, (word)flags, (word)&from, (word)&length);
    number(name, got);
    if (got < 0) return;
    if (got > 0 && got <= (sword)sizeof buffer) put(buffer, got < (sword)room ? (word)got : room), text("\n");
    number("length", length);
    if (length == 16) {
        number("family", from.family);
        for (int i = 0; i < 4; i++) number("address", from.address[i]);
    }
}

static sword posted(sword fd, const char *data, word length, word address, unsigned short port) {
    static struct internet_name to;
    to = loopback(address, port);
    return six(CALL_SENDTO, (word)fd, (word)data, length, 0, (word)&to, sizeof to);
}

// UDP の伝文と、相手を決めたソケット。
// ソケット `fd` の inode 番号。
static word inode_of(sword fd) {
    static char path[32] = "/proc/self/fd/";
    char answer[64];
    int used = 14;
    if (fd >= 10) path[used++] = (char)('0' + fd / 10);
    path[used++] = (char)('0' + fd % 10);
    path[used] = 0;
    sword got = call4(CALL_READLINKAT, (word)-100, (word)path, (word)answer, sizeof answer);
    word inode = 0;
    for (sword i = 0; i < got; i++)
        if (answer[i] >= '0' && answer[i] <= '9') inode = inode * 10 + (word)(answer[i] - '0');
    return inode;
}

static word port_of(sword fd) {
    static struct internet_name at;
    static int length;
    length = 16;
    call3(CALL_GETSOCKNAME, (word)fd, (word)&at, (word)&length);
    return swapped(at.port);
}

static word digits(const char *at, int base) {
    word value = 0;
    for (; *at; at++) {
        int digit = *at >= '0' && *at <= '9' ? *at - '0' : *at >= 'A' && *at <= 'F' ? *at - 'A' + 10 : base;
        if (digit >= base) break;
        value = value * (word)base + (word)digit;
    }
    return value;
}

// 表の行のうち、inode 番号が `inode` で、0 でない port が合うものの欄を書く。
static void tabled(const char *name, const char *path, word inode, word local, word remote) {
    static char all[65536];
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word)path, 0, 0);
    word used = 0;
    sword got;
    while (used < sizeof all - 1 && (got = call3(CALL_READ, (word)fd, (word)(all + used), sizeof all - 1 - used)) > 0) used += (word)got;
    call3(CALL_CLOSE, (word)fd, 0, 0);
    all[used] = 0;
    char *at = all;
    while (*at && *at != '\n') at++;
    int found = 0, more = *at == '\n';
    while (more && *++at) {
        char *field[20];
        int count = 0;
        while (*at && *at != '\n') {
            while (*at == ' ') *at++ = 0;
            if (*at == '\n' || !*at) break;
            if (count < 20) field[count++] = at;
            while (*at && *at != ' ' && *at != '\n') at++;
        }
        more = *at == '\n';
        *at = 0;
        if (count >= 10 && digits(field[9], 10) == inode && (!local || digits(field[1] + 9, 16) == local) && (!remote || digits(field[2] + 9, 16) == remote)) {
            found++;
            text(name);
            text(" ");
            field[1][8] = 0;
            field[2][8] = 0;
            text(field[1]);
            number(" own", digits(field[1] + 9, 16) == local);
            text(field[2]);
            number(" port", digits(field[2] + 9, 16) == remote);
            text(field[3]);
            text(" ");
            // (伝文の占める大きさはカーネルの組み立て方で変わるので、有るかだけを比べる)
            if (same(path, "/proc/net/udp")) number("queued", digits(field[4] + 9, 16) > 0);
            else text(field[4]);
            number(" uid", digits(field[7], 10) == (word)call3(CALL_GETUID, 0, 0, 0));
            number("root", digits(field[7], 10) == 0);
        }
    }
    text(name);
    number(" found", found);
}

static void internet_table(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    const char *udp = "/proc/net/udp", *tcp = "/proc/net/tcp";
    int a = (int)call3(CALL_SOCKET, 2, 2, 0), b = (int)call3(CALL_SOCKET, 2, 2, 0);
    tabled("unbound", udp, inode_of(a), 0, 0);
    internet_bound("bound", a, 2, 0x7F000001, PORT(47950), 16);
    tabled("waiting", udp, inode_of(a), PORT(47950), 0);
    number("hello", posted(b, "hello", 5, 0x7F000001, PORT(47950)));
    number("empty", posted(b, "", 0, 0x7F000001, PORT(47950)));
    tabled("queued", udp, inode_of(a), PORT(47950), 0);
    tabled("sender", udp, inode_of(b), port_of(b), 0);
    number("connect", dialled(b, 0x7F000001, PORT(47950)));
    tabled("connected", udp, inode_of(b), port_of(b), PORT(47950));

    int server = (int)call3(CALL_SOCKET, 2, 1, 0), client = (int)call3(CALL_SOCKET, 2, 1, 0);
    tabled("new", tcp, inode_of(server), 0, 0);
    internet_bound("bound", server, 2, 0x7F000001, PORT(47951), 16);
    tabled("only bound", tcp, inode_of(server), PORT(47951), 0);
    number("listen", call3(CALL_LISTEN, (word)server, 3, 0));
    tabled("listening", tcp, inode_of(server), PORT(47951), 0);
    number("connect", dialled(client, 0x7F000001, PORT(47951)));
    word from = port_of(client);
    tabled("one queued", tcp, inode_of(server), PORT(47951), 0);
    tabled("client", tcp, inode_of(client), from, PORT(47951));
    tabled("not accepted", tcp, 0, PORT(47951), from);
    int held = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    tabled("accepted", tcp, inode_of(held), PORT(47951), from);
    number("sent", said(client, "abc", 3));
    pause_for(20);
    tabled("arrived", tcp, inode_of(held), PORT(47951), from);
    number("shut", call3(CALL_SHUTDOWN, (word)client, 1, 0));
    // (終わりの確認は遅れて返る)
    pause_for(300);
    tabled("half closed", tcp, inode_of(client), from, PORT(47951));
    tabled("told", tcp, inode_of(held), PORT(47951), from);
    heard("data", held, 9, 0);
    heard("end", held, 9, 0);
    tabled("read", tcp, inode_of(held), PORT(47951), from);
    call3(CALL_CLOSE, (word)held, 0, 0);
    pause_for(20);
    tabled("both closed", tcp, inode_of(client), from, PORT(47951));
    tabled("over", tcp, 0, from, PORT(47951));
    tabled("passive", tcp, 0, PORT(47951), from);
    call3(CALL_CLOSE, (word)client, 0, 0);
    tabled("after", tcp, 0, from, PORT(47951));

    int again = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("connect", dialled(again, 0x7F000001, PORT(47951)));
    from = port_of(again);
    held = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    call3(CALL_CLOSE, (word)again, 0, 0);
    pause_for(20);
    tabled("gone", tcp, 0, from, PORT(47951));
    tabled("left", tcp, inode_of(held), PORT(47951), from);
    call3(CALL_CLOSE, (word)held, 0, 0);
    pause_for(20);
    tabled("finished", tcp, 0, from, PORT(47951));
    tabled("last", tcp, 0, PORT(47951), from);
}

// 名前を引くのに使うもの: 届かなかった知らせの受け方、伝文をまとめた送り、番地の一覧の問い合わせ。
static void reports_of(const char *name, int fd, int room) {
    unsigned char value[8] = {0x23, 0x23, 0x23, 0x23, 0x23, 0x23, 0x23, 0x23};
    int length = room;
    number(name, call5(CALL_GETSOCKOPT, (word)fd, 0, 11, (word)value, (word)&length));
    number("length", length);
    for (int i = 0; i < 5; i++) number("byte", value[i]);
}

struct netlink_name { unsigned short family, pad; unsigned int port, groups; };
struct netlink_header { unsigned int length; unsigned short type, flags; unsigned int sequence, port; };

// lo の番地の伝文の属性のうち、番地・名前・旗を書く。
static void loopback_attributes(const unsigned char *at, const unsigned char *end) {
    while (at + 4 <= end) {
        unsigned short length = (unsigned short)(at[0] | at[1] << 8), kind = (unsigned short)(at[2] | at[3] << 8);
        if (kind == 1 || kind == 2 || kind == 3 || kind == 8) {
            number("attribute", kind);
            for (int i = 4; i < length; i++) number("value", at[i]);
        }
        at += (length + 3) & ~3;
    }
}

static void listed_addresses(int fd, unsigned int port) {
    static unsigned int buffer[2048];
    static struct netlink_name from;
    for (;;) {
        int length = sizeof from;
        sword got = six(CALL_RECVFROM, (word)fd, (word)buffer, sizeof buffer, 0, (word)&from, (word)&length);
        if (got < 16) { number("receive", got); return; }
        const unsigned char *at = (const unsigned char *)buffer, *end = at + got;
        while (at + 16 <= end) {
            const struct netlink_header *header = (const struct netlink_header *)at;
            int ours = header->sequence == 7 && header->port == port;
            if (header->type == 3) {
                number("done", ours);
                number("from", from.port);
                number("from length", length);
                return;
            }
            const unsigned char *body = at + 16;
            unsigned int index = body[4] | (unsigned int)body[5] << 8;
            if (header->type == 20 && index == 1) {
                number("address message", ours);
                number("multi", header->flags & 2);
                for (int i = 0; i < 4; i++) number("field", body[i]);
                loopback_attributes(body + 8, at + header->length);
            }
            at += (header->length + 3) & ~3u;
        }
    }
}

// 装置だけが知る命令を、装置でない記述子へ。
static void device_commands(void) {
    static const unsigned int commands[] = {0x80081272u, 0x1260, 0x1268, 0x1277, 0x1261, 0x125F, 0x125D, 0x5603, 0x5606, 0x5600, 0x4B33, 0x4B44, 0x4B4D, 0x80285700u, 0x80045705u, 0x80045704u, 0x024B, 0x0301, 0x80247009u, 0x4C05, 0x1234};
    static const char *const names[] = {"/dev/null", "/dev/zero", "/dev/full", "/dev/urandom", "/dev/random", "device-file", "."};
    static char room[256];
    int ends[2];
    call3(SYS_close, (word)call4(SYS_openat, (word)-100, (word)"device-file", 0101, 0600), 0, 0);
    for (word at = 0; at < sizeof names / sizeof names[0]; at++) {
        int fd = (int)call4(SYS_openat, (word)-100, (word)names[at], 0, 0);
        text(names[at]);
        text("\n");
        for (word command = 0; command < sizeof commands / sizeof commands[0]; command++) number("told", call3(SYS_ioctl, (word)fd, commands[command], (word)room));
        call3(SYS_close, (word)fd, 0, 0);
    }
    // (始めから開いている出力も、待たない印を ioctl で付け外しできる)
    for (int asked = 1; asked >= 0; asked--) {
        static int value;
        value = asked;
        number("nonblocking", call3(SYS_ioctl, 1, 0x5421, (word)&value));
        number("flag", (call3(CALL_FCNTL, 1, 3, 0) & 04000) != 0);
    }
    call3(CALL_PIPE, (word)ends, 0, 0);
    int local = (int)call3(CALL_SOCKET, 1, 1, 0);
    int internet = (int)call3(CALL_SOCKET, 2, 1, 0);
    int others[] = {ends[0], local, internet};
    for (word at = 0; at < 3; at++) {
        text("other\n");
        for (word command = 0; command < sizeof commands / sizeof commands[0]; command++) number("told", call3(SYS_ioctl, (word)others[at], commands[command], (word)room));
    }
}

// 特権の要る呼び出し。arm64 の番号、続きは i386 の番号。
#ifdef __aarch64__
enum { CALL_CHROOT = 51, CALL_MOUNT = 40, CALL_UMOUNT2 = 39, CALL_PIVOT_ROOT = 41, CALL_SWAPON = 224, CALL_SWAPOFF = 225, CALL_REBOOT = 142, CALL_SETHOSTNAME = 161, CALL_SETDOMAINNAME = 162, CALL_UNSHARE = 97, CALL_SIGNAL = 129, CALL_SIGNAL_THREAD = 131 };
#elif defined(__x86_64__)
enum { CALL_CHROOT = 161, CALL_MOUNT = 165, CALL_UMOUNT2 = 166, CALL_PIVOT_ROOT = 155, CALL_SWAPON = 167, CALL_SWAPOFF = 168, CALL_REBOOT = 169, CALL_SETHOSTNAME = 170, CALL_SETDOMAINNAME = 171, CALL_UNSHARE = 272, CALL_SIGNAL = 62, CALL_SIGNAL_THREAD = 234 };
#else
enum { CALL_CHROOT = 61, CALL_MOUNT = 21, CALL_UMOUNT2 = 52, CALL_PIVOT_ROOT = 217, CALL_SWAPON = 87, CALL_SWAPOFF = 115, CALL_REBOOT = 88, CALL_SETHOSTNAME = 74, CALL_SETDOMAINNAME = 121, CALL_UNSHARE = 310, CALL_SIGNAL = 37, CALL_SIGNAL_THREAD = 270 };
#endif

// 同じ置き場所の引数で、断り方を並べる。
static void privileged_on(const char *title, word path) {
    text(title);
    text("\n");
    number("chroot", call3(CALL_CHROOT, path, 0, 0));
    number("umount", call3(CALL_UMOUNT2, path, 0, 0));
    number("umount link", call3(CALL_UMOUNT2, path, 8, 0));
    number("umount flag", call3(CALL_UMOUNT2, path, 0x40, 0));
    number("mount", call5(CALL_MOUNT, (word)"none", path, (word)"tmpfs", 0, 0));
    number("swapon", call3(CALL_SWAPON, path, 0, 0));
    number("swapon flag", call3(CALL_SWAPON, path, (word)-1, 0));
    number("swapoff", call3(CALL_SWAPOFF, path, 0, 0));
}

// pivot_root の権限と名前の順はカーネルの版で違う (7.0 から名前が先) ので、本物とは比べず、名乗る版 6.8 の答えを試験が持つ。
static void pivot_order(void) {
    number("unmapped", call3(CALL_PIVOT_ROOT, 1, 1, 0));
    number("file", call3(CALL_PIVOT_ROOT, (word)"/bin", (word)"/nonexistent", 0));
    number("missing", call3(CALL_PIVOT_ROOT, (word)"/nonexistent", (word)"/nonexistent", 0));
    number("empty", call3(CALL_PIVOT_ROOT, (word)"", (word)"", 0));
}

static void privileged(void) {
    static char long_name[5000];
    for (word at = 0; at + 1 < sizeof long_name; at++) long_name[at] = 'x';
    call3(SYS_close, (word)call4(SYS_openat, (word)-100, (word)"privileged-file", 0101, 0600), 0, 0);
    privileged_on("unmapped", 1);
    privileged_on("directory", (word)".");
    number("pivot", call3(CALL_PIVOT_ROOT, (word)".", (word)".", 0));
    privileged_on("file", (word)"privileged-file");
    privileged_on("missing", (word)"/nonexistent");
    privileged_on("long", (word)long_name);
    privileged_on("empty", (word)"");
    number("bad type", call5(CALL_MOUNT, (word)"none", (word)".", 1, 0, 0));
    number("bad source", call5(CALL_MOUNT, 1, (word)".", (word)"tmpfs", 0, 0));
    number("long type", call5(CALL_MOUNT, (word)"none", (word)".", (word)long_name, 0, 0));
    number("long source", call5(CALL_MOUNT, (word)long_name, (word)".", (word)"tmpfs", 0, 0));
    number("bad data", call5(CALL_MOUNT, (word)"none", (word)".", (word)"tmpfs", 0, 1));
    number("no strings", call5(CALL_MOUNT, 0, (word)".", 0, 0, 0));
    number("no target", call5(CALL_MOUNT, 0, 0, 0, 0, 0));
    number("reboot", call4(CALL_REBOOT, 0, 0, 0, 0));
    number("hostname", call3(CALL_SETHOSTNAME, (word)"x", 1, 0));
    number("hostname long", call3(CALL_SETHOSTNAME, 1, 65, 0));
    number("domain", call3(CALL_SETDOMAINNAME, (word)"x", 1, 0));
    // (利用者の名前空間を作る旗は、識別が変わるので含めない)
    static const unsigned int flags[] = {0, 0x80, 0x100, 0x200, 0x400, 0x800, 0x10000, 0x20000, 0x40000, 0x02000000, 0x04000000, 0x08000000, 0x20000000, 0x40000000, 1, 0x80000000u};
    for (word at = 0; at < sizeof flags / sizeof flags[0]; at++) number("unshare", call3(CALL_UNSHARE, flags[at], 0, 0));
    number("kill first", call3(CALL_SIGNAL, 1, 15, 0));
    number("ask first", call3(CALL_SIGNAL, 1, 0, 0));
    number("kill first badly", call3(CALL_SIGNAL, 1, 65, 0));
    number("kill first thread", call3(CALL_SIGNAL_THREAD, 1, 1, 15));
    number("kill first of another", call3(CALL_SIGNAL_THREAD, 2, 1, 15));
}

// 経路の口の一覧のうち、ループバックのものを出す。`kind` は尋ねる種類。新しいカーネルだけが持つ属性は選ばない。
static void route_listing(int route, unsigned short kind) {
    static struct { struct netlink_header header; unsigned char body[16]; } request;
    static unsigned char room[32768];
    static const unsigned short links[] = {1, 2, 3, 4, 6, 13, 16, 17, 27, 30, 31, 32, 33};
    // (経路と規則は IPv4 だけを尋ねる。家族を指定しないと、IPv6 の使える機械は IPv6 の分も並べる)
    request = (__typeof__(request)){{32, kind, 0x301, 5, 0}, {kind == 18 ? 0 : 2}};
    number("ask", six(CALL_SENDTO, (word)route, (word)&request, 32, 0, 0, 0));
    for (int done = 0; !done;) {
        sword length = six(CALL_RECVFROM, (word)route, (word)room, sizeof room, 0, 0, 0);
        if (length < 16) break;
        for (sword at = 0; at + 16 <= length;) {
            const unsigned char *message = room + at;
            unsigned int size = *(const unsigned int *)message;
            unsigned short type = *(const unsigned short *)(message + 4);
            at += (size + 3) & ~3u;
            if (type == 3) {
                number("done", size);
                done = 1;
                break;
            }
            unsigned int fixed = type == 16 ? 16 : 12;
            const unsigned char *head = message + 16;
            // 口は番号 1、経路は出る口が 1 のもの、規則は全て。
            int ours = type == 32 || (type == 16 && *(const unsigned int *)(head + 4) == 1);
            for (unsigned int attribute = 16 + fixed; type == 24 && attribute + 4 <= size; attribute += (*(const unsigned short *)(message + attribute) + 3) & ~3u)
                if (*(const unsigned short *)(message + attribute + 2) == 4) ours = *(const unsigned int *)(message + attribute + 4) == 1;
            if (!ours) continue;
            number("type", type);
            number("flags", *(const unsigned short *)(message + 6));
            for (unsigned int byte = 0; byte < fixed; byte++) number("head", head[byte]);
            // (口の属性の並びはカーネルの版で違うので、口は選んだ種類の順に探す)
            for (word i = 0; i < (type == 16 ? sizeof links / sizeof *links : 1); i++) {
                for (unsigned int attribute = 16 + fixed; attribute + 4 <= size;) {
                    unsigned short whole = *(const unsigned short *)(message + attribute), name = *(const unsigned short *)(message + attribute + 2);
                    if (type != 16 || name == links[i]) {
                        number("attribute", name);
                        for (unsigned int byte = 4; byte < whole; byte++) number("byte", message[attribute + byte]);
                    }
                    attribute += (whole + 3) & ~3u;
                }
            }
        }
    }
}

// 経路の口へ設定を変える頼みや、頼みでない伝文を送った返し。
static void route_refusal(int route, unsigned short kind, unsigned short flags) {
    static struct { struct netlink_header header; unsigned char body[8]; } request;
    static unsigned char room[256];
    request = (__typeof__(request)){{24, kind, flags, 6, 0}, {0, 1, 2, 3, 4, 5, 6, 7}};
    number("kind", kind);
    number("send", six(CALL_SENDTO, (word)route, (word)&request, 24, 0, 0, 0));
    sword length = six(CALL_RECVFROM, (word)route, (word)room, sizeof room, 0x40, 0, 0);
    number("answer", length);
    if (length < 20) return;
    number("type", *(unsigned short *)(room + 4));
    number("answer flags", *(unsigned short *)(room + 6));
    number("error", *(int *)(room + 16));
    // (答えの番号はソケットのもので、機械で違う)
    for (sword byte = 20; byte < length; byte++) number("byte", room[byte]);
}

static void route_tables(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int route = (int)call3(CALL_SOCKET, 16, 3, 0);
    static const unsigned short kinds[] = {18, 26, 34};
    for (word i = 0; i < sizeof kinds / sizeof *kinds; i++) route_listing(route, kinds[i]);
    static const unsigned short changes[][2] = {{16, 5}, {17, 1}, {19, 1}, {20, 5}, {21, 1}, {24, 0x605}, {25, 1}, {20, 4}, {20, 0}, {2, 5}, {2, 1}, {14, 5}};
    for (word i = 0; i < sizeof changes / sizeof *changes; i++) route_refusal(route, changes[i][0], changes[i][1]);
}

// ソケットへの口の `ioctl`。ループバックを尋ね、変える命令は断られる。
static void interface_requests(void) {
    static const unsigned short commands[] = {0x8910, 0x8913, 0x8915, 0x8917, 0x8919, 0x891B, 0x891D, 0x8921, 0x8927, 0x8933, 0x8942, 0x8970, 0x8914, 0x891E, 0x8922, 0x8923, 0x8924, 0x8943, 0x890B, 0x890C, 0x8916, 0x8918, 0x891A, 0x891C, 0x8953, 0x8955};
    static const char *const names[] = {"lo", "nosuch0", "lo:7"};
    static unsigned char request[40];
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int sockets[] = {(int)call3(CALL_SOCKET, 2, 2, 0), (int)call3(CALL_SOCKET, 2, 1, 0), (int)call3(CALL_SOCKET, 1, 1, 0), (int)call3(CALL_SOCKET, 16, 3, 0), (int)call4(CALL_OPENAT, (word)-100, (word) "/dev/null", 0, 0)};
    for (word socket = 0; socket < sizeof sockets / sizeof *sockets; socket++) {
        for (word name = 0; name < sizeof names / sizeof *names; name++) {
            for (word command = 0; command < sizeof commands / sizeof *commands; command++) {
                for (word at = 0; at < sizeof request; at++) request[at] = 0xAA;
                for (word at = 0; at < 16; at++) request[at] = 0;
                for (word at = 0; names[name][at]; at++) request[at] = (unsigned char)names[name][at];
                // (番号から名前は、番号 1 を尋ねる)
                if (commands[command] == 0x8910) request[16] = 1, request[17] = request[18] = request[19] = 0;
                number("command", commands[command]);
                sword told = call3(SYS_ioctl, (word)sockets[socket], commands[command], (word)request);
                number("told", told);
                if (told == 0)
                    for (word at = 0; at < sizeof request; at++) number("byte", request[at]);
            }
        }
        // 口の並びは、ホストの他の口を含むので、初めの一つ (ループバック) だけを見る。
        static struct { int length; const void *buffer; } list;
        static unsigned char room[40];
        list.length = sizeof(word) == 8 ? 40 : 32;
        list.buffer = room;
        number("list", call3(SYS_ioctl, (word)sockets[socket], 0x8912, (word)&list));
        number("length", list.length);
        for (word at = 0; at < 24; at++) number("byte", room[at]);
        list.length = 3;
        number("short", call3(SYS_ioctl, (word)sockets[socket], 0x8912, (word)&list));
        number("length", list.length);
    }
    number("unmapped", call3(SYS_ioctl, (word)sockets[0], 0x8913, 1));
}

static void internet_names(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int a = (int)call3(CALL_SOCKET, 2, 2, 0), one = 1;
    reports_of("unset", a, 4);
    number("byte set", call5(CALL_SETSOCKOPT, (word)a, 0, 11, (word)&one, 1));
    reports_of("one byte", a, 1);
    reports_of("two bytes", a, 2);
    reports_of("long room", a, 8);
    number("empty set", call5(CALL_SETSOCKOPT, (word)a, 0, 11, (word)&one, 0));
    reports_of("cleared", a, 4);
    number("set", call5(CALL_SETSOCKOPT, (word)a, 0, 11, (word)&one, 4));
    number("unheard", posted(a, "x", 1, 0x7F000001, PORT(47959)));
    from_of("told", a, 9, 0x40);
    from_of("told once", a, 9, 0x40);
    int local = (int)call3(CALL_SOCKET, 1, 2, 0);
    number("local set", call5(CALL_SETSOCKOPT, (word)local, 0, 11, (word)&one, 4));
    reports_of("local", local, 4);

    static struct { const void *base; word length; } parts[2] = {{"abc", 3}, {"defg", 4}};
    static struct { struct message_header header; unsigned int sent; } messages[2];
    int b = (int)call3(CALL_SOCKET, 2, 2, 0), c = (int)call3(CALL_SOCKET, 2, 2, 0);
    internet_bound("bound", b, 2, 0x7F000001, PORT(47952), 16);
    number("connect", dialled(c, 0x7F000001, PORT(47952)));
    messages[0].header = (struct message_header){0, 0, &parts[0], 1, 0, 0, 0};
    messages[1].header = (struct message_header){0, 0, &parts[0], 2, 0, 0, 0};
    number("many", call4(CALL_SENDMMSG, (word)c, (word)messages, 2, 0));
    number("first length", messages[0].sent);
    number("second length", messages[1].sent);
    from_of("first", b, 9, 0x40);
    from_of("second", b, 9, 0x40);
    number("none", call4(CALL_SENDMMSG, (word)c, (word)messages, 0, 0));
    number("not a socket", call4(CALL_SENDMMSG, 1, (word)messages, 1, 0));
#ifdef __i386__
    static word arguments[4];
    arguments[0] = (word)c, arguments[1] = (word)messages, arguments[2] = 1, arguments[3] = 0;
    number("many through socketcall", call3(CALL_SOCKETS, 20, (word)arguments, 0));
    from_of("third", b, 9, 0x40);
#endif

    static struct netlink_name kernel = {16, 0, 0, 0}, self;
    int route = (int)call3(CALL_SOCKET, 16, 3, 0), length = sizeof self;
    number("route", route > 0);
    setting("route kind", route, 3);
    setting("route domain", route, 39);
    number("bind", call3(CALL_BIND, (word)route, (word)&kernel, sizeof kernel));
    number("name", call3(CALL_GETSOCKNAME, (word)route, (word)&self, (word)&length));
    number("name length", length);
    number("own process", self.port == (unsigned int)call3(CALL_GETPID, 0, 0, 0));
    static struct { struct netlink_header header; unsigned char family[4]; } request = {{20, 22, 0x301, 7, 0}, {2, 0, 0, 0}};
    number("ask", sent_to(route, &request, sizeof request, 0, &kernel, sizeof kernel));
    listed_addresses(route, self.port);
    number("empty", six(CALL_RECVFROM, (word)route, (word)&request, sizeof request, 0x40, 0, 0));
}

// 機械の外へのつなぎ。呼ぶ側が相手を引き受ける。
static void outbound(void) {
    int fd = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("connect", dialled(fd, 0xC0000207, 7));
    internet_asked("peer", CALL_GETPEERNAME, fd, 16);
    number("send", said(fd, "ping", 4));
    number("shut", call3(CALL_SHUTDOWN, (word)fd, 1, 0));
    char reply[16];
    sword got;
    while ((got = six(CALL_RECVFROM, (word)fd, (word)reply, sizeof reply - 1, 0, 0, 0)) > 0) {
        reply[got] = 0;
        text(reply);
    }
    number("\nend", got);
    int other = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("refused", dialled(other, 0xC0000207, 9));
}

static void internet_udp(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int a = (int)call3(CALL_SOCKET, 2, 2, 0), b = (int)call3(CALL_SOCKET, 2, 2, 17);
    static char big[70000];
    state("fresh", a);
    internet_asked("fresh name", CALL_GETSOCKNAME, a, 16);
    internet_asked("fresh peer", CALL_GETPEERNAME, a, 16);
    from_of("nothing", a, 9, 0x40);
    number("no destination", said(a, "x", 1));
    number("listen", call3(CALL_LISTEN, (word)a, 1, 0));
    number("accept", call4(CALL_ACCEPT, (word)a, 0, 0, 0));
    setting("kind", a, 3);
    setting("protocol", a, 38);
    internet_bound("bound", b, 2, 0x7F000001, PORT(47940), 16);
    number("sendto", posted(a, "hello", 5, 0x7F000001, PORT(47940)));
    internet_asked("sender", CALL_GETSOCKNAME, a, 16);
    state("arrived", b);
    from_of("cut", b, 2, 0);
    state("taken", b);
    number("one", posted(a, "one", 3, 0, PORT(47940)));
    number("empty", posted(a, "", 0, 0x7F000001, PORT(47940)));
    number("three", posted(a, "three", 5, 0x7F000001, PORT(47940)));
    state("queued", b);
    from_of("peek", b, 9, 2);
    from_of("first", b, 9, 0);
    state("next", b);
    from_of("second", b, 9, 0);
    from_of("whole", b, 2, 0x20);
    from_of("drained", b, 9, 0x40);
    number("port zero", posted(a, "x", 1, 0x7F000001, 0));
    number("longest", posted(a, big, 65507, 0x7F000001, PORT(47940)));
    number("too long", posted(a, big, 65508, 0x7F000001, PORT(47940)));
    state("long", b);
    number("received", call3(CALL_READ, (word)b, (word)big, sizeof big));
    number("broadcast", posted(a, "x", 1, 0xFFFFFFFF, PORT(47940)));
    number("unheard", posted(a, "x", 1, 0x7F000001, PORT(47949)));
    setting("unheard error", a, 4);

    int c = (int)call3(CALL_SOCKET, 2, 2, 0);
    number("connect", dialled(c, 0x7F000001, PORT(47949)));
    internet_asked("connected name", CALL_GETSOCKNAME, c, 16);
    internet_asked("connected peer", CALL_GETPEERNAME, c, 16);
    state("connected", c);
    number("send", said(c, "x", 1));
    state("refused", c);
    number("send told", said(c, "x", 1));
    number("send again", said(c, "x", 1));
    setting("error", c, 4);
    setting("error again", c, 4);
    number("send", said(c, "x", 1));
    from_of("recv refused", c, 9, 0x40);
    from_of("recv after", c, 9, 0x40);

    number("reconnect", dialled(c, 0x7F000001, PORT(47940)));
    number("send", call3(SYS_write, (word)c, (word) "from c", 6));
    from_of("got", b, 9, 0);
    static struct internet_name name;
    static int length;
    length = sizeof name;
    call3(CALL_GETSOCKNAME, (word)c, (word)&name, (word)&length);
    number("intruder", posted(a, "intruder", 8, 0x7F000001, swapped(name.port)));
    number("reply", posted(b, "reply", 5, 0x7F000001, swapped(name.port)));
    from_of("filtered", c, 9, 0x40);
    from_of("only", c, 9, 0x40);
    number("elsewhere", posted(c, "z", 1, 0x7F000001, PORT(47940)));
    from_of("got", b, 9, 0);
    number("unspecified", call3(CALL_CONNECT, (word)c, (word)big + 69000, 16));
    internet_asked("left name", CALL_GETSOCKNAME, c, 16);
    internet_asked("left peer", CALL_GETPEERNAME, c, 16);

    int d = (int)call3(CALL_SOCKET, 2, 2, 0);
    number("shut unconnected", call3(CALL_SHUTDOWN, (word)d, 2, 0));
    state("shut", d);
    from_of("recv", d, 9, 0x40);
    from_of("recv waiting", d, 9, 0);
    number("send", posted(d, "x", 1, 0x7F000001, PORT(47940)));
    int e = (int)call3(CALL_SOCKET, 2, 2, 0);
    number("connect", dialled(e, 0x7F000001, PORT(47940)));
    number("shut read", call3(CALL_SHUTDOWN, (word)e, 0, 0));
    state("read shut", e);
    from_of("recv", e, 9, 0x40);
    number("send", said(e, "x", 1));
    number("shut write", call3(CALL_SHUTDOWN, (word)e, 1, 0));
    state("write shut", e);
    number("send", said(e, "x", 1));
    from_of("sent before", b, 9, 0x40);

    // 後から持った方が受け、番地を決めた方が先。
    int x = (int)call3(CALL_SOCKET, 2, 2, 0), y = (int)call3(CALL_SOCKET, 2, 2, 0), z = (int)call3(CALL_SOCKET, 2, 2, 0);
    asking("reuse", x, 2, 1, 4);
    asking("reuse", y, 2, 1, 4);
    asking("reuse", z, 2, 1, 4);
    internet_bound("x", x, 2, 0x7F000001, PORT(47941), 16);
    internet_bound("y", y, 2, 0x7F000001, PORT(47941), 16);
    internet_bound("z", z, 2, 0, PORT(47941), 16);
    number("to", posted(a, "who", 3, 0x7F000001, PORT(47941)));
    state("x", x);
    state("y", y);
    state("z", z);
    number("to other", posted(a, "who", 3, 0x7F000002, PORT(47941)));
    state("z", z);

    // `sendmsg` と `recvmsg` は、TCP では番地を見ず、UDP では番地を読み書きする。
    static struct { const void *base; word length; } out[2] = {{"abc", 3}, {"defg", 4}};
    static struct message_header sent, got;
    static struct internet_name to, from;
    int server = (int)call3(CALL_SOCKET, 2, 1, 0);
    internet_bound("server", server, 2, 0x7F000001, PORT(47943), 16);
    number("listen", call3(CALL_LISTEN, (word)server, 1, 0));
    int client = (int)call3(CALL_SOCKET, 2, 1, 0);
    number("connect", dialled(client, 0x7F000001, PORT(47943)));
    int end = (int)call4(CALL_ACCEPT, (word)server, 0, 0, 0);
    sent = (struct message_header){0, 0, out, 2, 0, 0, 0};
    number("send", call3(CALL_SENDMSG, (word)client, (word)&sent, 0));
    got = (struct message_header){&from, sizeof from, 0, 0, 0, 0, 0};
    message_in("stream", end, &got, 0);
    to = loopback(0x7F000001, PORT(47940));
    sent = (struct message_header){&to, sizeof to, out, 2, 0, 0, 0};
    number("send", call3(CALL_SENDMSG, (word)a, (word)&sent, 0));
    got = (struct message_header){&from, sizeof from, 0, 0, 0, 0, 0};
    message_in("datagram", b, &got, 0);
    number("family", from.family);
    for (int i = 0; i < 4; i++) number("address", from.address[i]);

    // 待つ読みは、届くまで待つ。
    sword child = fork_process();
    if (child == 0) {
        pause_for(20);
        leave(posted(a, "late", 4, 0x7F000001, PORT(47940)) == 4 ? 0 : 1);
    }
    from_of("waited", b, 9, 0);
    int status = 0;
    wait_for(child, &status, 0);
    number("child", status);
}

// `cmsghdr` と `struct ucred`。
struct offer { word length; int level, type; int process, user, group; };

// 一つの補助の内容を添えて送り、送れたら受けて、受け手に何が見えるかを出す。
static void offering(const char *name, int from, int to, struct message_header *sent, void *control, word length) {
    sent->control = control, sent->control_length = length;
    sword got = call3(CALL_SENDMSG, (word)from, (word)sent, 0);
    number(name, got);
    sent->control = 0, sent->control_length = 0;
    if (got < 0) return;
    static char room[64];
    static struct message_header header;
    header = (struct message_header){0, 0, 0, 0, room, sizeof room, 0};
    static struct { void *base; word length; } one[1];
    static char data[16];
    one[0].base = data, one[0].length = sizeof data;
    header.pieces = one, header.count = 1;
    message_in("offered", to, &header, 0x40);
}

// `sendmsg` に添える資格。
static void offered(int from, int to, struct message_header *sent) {
    static struct offer offer;
    int process = (int)call3(SYS_getpid, 0, 0, 0), user = (int)call3(CALL_GETUID, 0, 0, 0), group = (int)call3(CALL_GETGID, 0, 0, 0);
    word header = __builtin_offsetof(struct offer, process);
    offer = (struct offer){header + 12, 1, 2, process, user, group};
    offering("own credentials", from, to, sent, &offer, sizeof offer);
    offer.process = 1;
    offering("another process", from, to, sent, &offer, sizeof offer);
    offer.process = process, offer.user = user + 1;
    offering("another user", from, to, sent, &offer, sizeof offer);
    offer.user = user, offer.group = group + 1;
    offering("another group", from, to, sent, &offer, sizeof offer);
    offer.group = group, offer.length = header - 1;
    offering("short header", from, to, sent, &offer, sizeof offer);
    offer.length = sizeof offer + 1;
    offering("longer than the buffer", from, to, sent, &offer, sizeof offer);
    offer.length = header + 8;
    offering("short credentials", from, to, sent, &offer, sizeof offer);
    offer.length = header, offer.type = 99;
    offering("unknown type", from, to, sent, &offer, sizeof offer);
    offer.level = 41;
    offering("another level", from, to, sent, &offer, sizeof offer);
    offering("no room for a header", from, to, sent, &offer, header - 1);
    offering("unreadable control", from, to, sent, (void *)16, sizeof offer);
}

// `sendmsg` と `recvmsg`。
static void envelopes(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    static char control[64], room[16];
    static struct { const void *base; word length; } out[2] = {{"abc", 3}, {"defg", 4}};
    for (word type = 1; type <= 2; type++) {
        int ends[2] = {-1, -1};
        call4(CALL_SOCKETPAIR, 1, type, 0, (word)ends);
        static struct message_header sent, got;
        sent = (struct message_header){0, 0, out, 2, 0, 0, 0};
        number("send", call3(CALL_SENDMSG, (word)ends[0], (word)&sent, 0));
        got = (struct message_header){0, 32, 0, 0, control, sizeof control, 0};
        message_in("no name", ends[1], &got, 0);
        number("send", call3(CALL_SENDMSG, (word)ends[0], (word)&sent, 0));
        got = (struct message_header){room, sizeof room, 0, 0, 0, 0, 0};
        message_in("peek", ends[1], &got, 2);
        message_in("name", ends[1], &got, 0);
        message_in("none", ends[1], &got, 0x40);
        number("send", call3(CALL_SENDMSG, (word)ends[0], (word)&sent, 0));
        message_in("close on exec", ends[1], &got, 0x40000000);
        got.name_length = (word)-1;
        number("negative", call3(CALL_RECVMSG, (word)ends[1], (word)&got, 0x40));
        sent.name_length = (word)-1;
        number("negative without a name", call3(CALL_SENDMSG, (word)ends[0], (word)&sent, 0));
        sent.count = 1025;
        number("too many", call3(CALL_SENDMSG, (word)ends[0], (word)&sent, 0));
        sent.count = 0, sent.name_length = 0;
        number("no pieces", call3(CALL_SENDMSG, (word)ends[0], (word)&sent, 0));
        sent.count = 2;
        sent.pieces = (void *)16;
        number("unreadable pieces", call3(CALL_SENDMSG, (word)ends[0], (word)&sent, 0));
        number("unreadable header", call3(CALL_SENDMSG, (word)ends[0], 16, 0));
        number("not a socket", call3(CALL_SENDMSG, 1, 16, 0));
        sent.pieces = out;
        offered(ends[0], ends[1], &sent);
        call3(CALL_CLOSE, (word)ends[0], 0, 0);
        call3(CALL_CLOSE, (word)ends[1], 0, 0);
    }
    // 名前の指す相手へ。
    static struct local_name server = {1, {0, 's'}}, client = {1, {0, 'c'}}, from;
    sword s = call3(CALL_SOCKET, 1, 2, 0), c = call3(CALL_SOCKET, 1, 2, 0);
    call3(CALL_BIND, (word)s, (word)&server, 4);
    call3(CALL_BIND, (word)c, (word)&client, 4);
    static struct message_header sent, got;
    sent = (struct message_header){&server, 4, out, 2, 0, 0, 0};
    number("addressed", call3(CALL_SENDMSG, (word)c, (word)&sent, 0));
    got = (struct message_header){&from, sizeof from, 0, 0, 0, 0, 0};
    message_in("from a name", s, &got, 0);
    put(from.path + 1, 1), text("\n");
#ifdef __i386__
    static word arguments[3];
    arguments[0] = (word)c, arguments[1] = (word)&sent, arguments[2] = 0;
    number("sendmsg through socketcall", call3(CALL_SOCKETS, 16, (word)arguments, 0));
    got.name_length = sizeof from;
    static struct { void *base; word length; } one[1] = {{room, sizeof room}};
    got.pieces = one, got.count = 1;
    arguments[0] = (word)s, arguments[1] = (word)&got;
    number("recvmsg through socketcall", call3(CALL_SOCKETS, 17, (word)arguments, 0));
#endif
    number("done", 0);
}

// 疑似端末。
#ifdef __aarch64__
enum { CALL_PTY_POLL = CALL_PPOLL };
#elif defined(__x86_64__)
enum { CALL_PTY_POLL = CALL_PPOLL };
#else
enum { CALL_PTY_POLL = CALL_POLL };
#endif

enum { PTY_NONBLOCK = 04000, PTY_NOCTTY = 0400 };

// 今の `poll` の様子。
static sword terminal_events(int fd) {
    struct { int fd; short events, revents; } entry = {fd, 0x3c7, 0};
    sword zero[2] = {0, 0};
    word timeout = sizeof(word) == 8 ? (word)zero : 0;
    sword got = call5(CALL_PTY_POLL, (word)&entry, 1, timeout, 0, 8);
    return got < 0 ? got : entry.revents;
}

// 読んだ長さと内容。
static void terminal_reading(const char *name, int fd, word room) {
    static char data[256];
    sword got = call3(CALL_READ, (word)fd, (word)data, room);
    number(name, got);
    if (got > 0) put(data, (word)got), text("\n");
}

// 書いた後、本物が別の仕事として届けるのを待つ。
static void terminal_writing(const char *name, int fd, const char *data) {
    number(name, call3(CALL_WRITE, (word)fd, (word)data, length(data)));
    sword pause[2] = {0, 20000000};
    call3(CALL_NANOSLEEP, (word)pause, 0, 0);
}

static sword terminal_command(const char *name, int fd, word command, word argument) {
    sword got = call3(SYS_ioctl, (word)fd, command, argument);
    number(name, got);
    return got;
}

// 4 バイトの値を読む命令。
static void terminal_asking(const char *name, int fd, word command) {
    int value = -1;
    terminal_command(name, fd, command, (word)&value);
    number("value", value);
}

static char terminal_path[32];

// `/dev/ptmx` を開き、従属側の名前を `terminal_path` に作る。
static int terminal_master(void) {
    int master = (int)call4(SYS_openat, (word)-100, (word)"/dev/ptmx", 2 | PTY_NOCTTY | PTY_NONBLOCK, 0);
    number("master", master >= 0);
    unsigned int index = 0;
    call3(SYS_ioctl, (word)master, 0x80045430u, (word)&index);
    const char *prefix = "/dev/pts/";
    word used = 0;
    while (prefix[used]) terminal_path[used] = prefix[used], used++;
    char digits[12];
    int count = 0;
    do digits[count++] = (char)('0' + index % 10); while (index /= 10);
    while (count) terminal_path[used++] = digits[--count];
    terminal_path[used] = 0;
    return master;
}

static int terminal_slave(word flags) { return (int)call4(SYS_openat, (word)-100, (word)terminal_path, 2 | PTY_NOCTTY | flags, 0); }

// 行単位とこだまをやめて、`VMIN` と `VTIME` を決める。
static void terminal_raw(int fd, unsigned char minimum, unsigned char time) {
    static unsigned char settings[36];
    call3(SYS_ioctl, (word)fd, 0x5401, (word)settings);
    settings[12] &= (unsigned char)~(2 | 8);
    settings[17 + 5] = time;
    settings[17 + 6] = minimum;
    number("set", call3(SYS_ioctl, (word)fd, 0x5402, (word)settings));
}

static void terminals(void) {
    int master = terminal_master();
    int zero = 0, one = 1;
    number("locked slave", terminal_slave(0));
    terminal_asking("lock", master, 0x80045439u);
    number("unopened poll", terminal_events(master));
    terminal_reading("unopened read", master, 16);
    terminal_writing("unopened write", master, "ab");
    terminal_command("unlock", master, 0x40045431u, (word)&zero);
    int slave = terminal_slave(PTY_NONBLOCK);
    number("slave", slave >= 0);
    number("master poll", terminal_events(master));
    number("slave poll", terminal_events(slave));
    terminal_reading("echo", master, 16);
    terminal_reading("partial", slave, 16);
    terminal_asking("partial waiting", slave, 0x541b);
    terminal_writing("line", master, "cd\nef\x7fg\n");
    number("master poll", terminal_events(master));
    number("slave poll", terminal_events(slave));
    terminal_asking("waiting", slave, 0x541b);
    terminal_asking("shown", master, 0x541b);
    terminal_reading("first", slave, 3);
    terminal_reading("rest", slave, 16);
    terminal_reading("second", slave, 16);
    terminal_reading("echo", master, 64);
    terminal_writing("output", slave, "out\tx\n");
    terminal_reading("cooked", master, 64);
    number("lseek", call3(CALL_LSEEK, (word)master, 0, 0));
    number("slave lseek", call3(CALL_LSEEK, (word)slave, 0, 0));

    static unsigned char settings[44];
    terminal_command("get", slave, 0x5401, (word)settings);
    put(settings, 36), text("\n");
    terminal_command("get2", master, 0x802c542au, (word)settings);
    put(settings, 44), text("\n");
    terminal_command("get old", slave, 0x5405, (word)settings);
    put(settings, 17), text("\n");

    static unsigned short window[4] = {25, 80, 1, 2}, seen[4];
    terminal_command("set window", master, 0x5414, (word)window);
    terminal_command("window", slave, 0x5413, (word)seen);
    number("rows", seen[0]), number("columns", seen[1]);

    terminal_asking("number on slave", slave, 0x80045430u);
    terminal_command("foreground", slave, 0x540f, (word)&one);
    terminal_asking("master foreground", master, 0x540f);
    terminal_command("set foreground", slave, 0x5410, (word)&one);
    terminal_command("not mine", slave, 0x5422, 0);
    terminal_command("modem", slave, 0x5415, (word)&one);
    terminal_command("break", slave, 0x5409, 1);
    terminal_command("bad flush", slave, 0x540b, 3);
    terminal_command("bad flow", slave, 0x540a, 9);
    terminal_asking("carrier", slave, 0x5419);
    terminal_command("set carrier", slave, 0x541a, (word)&one);
    terminal_asking("carrier", master, 0x5419);
    // (在りえない番号。1 は、ディストリビューションの設定で答えが違う)
    static int missing = 100;
    terminal_command("bad discipline", slave, 0x5423, (word)&missing);
    terminal_asking("discipline", slave, 0x5424);
    terminal_asking("unsent", slave, 0x5411);
    terminal_command("fsync", slave, 0x5432, (word)settings);

    terminal_command("exclusive", slave, 0x540c, 0);
    number("excluded open", terminal_slave(0));
    terminal_asking("exclusive is", master, 0x80045440u);
    terminal_command("shared", slave, 0x540d, 0);
    sword peer = call3(SYS_ioctl, (word)master, 0x5441, 2 | PTY_NOCTTY | PTY_NONBLOCK);
    number("peer", peer >= 0);
    terminal_writing("to peer", master, "p\n");
    terminal_reading("peer read", (int)peer, 16);
    terminal_reading("echo", master, 64);
    call3(SYS_close, (word)peer, 0, 0);

    // 捨てる、止める、パケットモード。
    terminal_writing("typed", master, "gone\n");
    terminal_command("flush input", slave, 0x540b, 0);
    terminal_reading("flushed", slave, 16);
    terminal_reading("echo stays", master, 64);
    terminal_command("packet", master, 0x5420, (word)&one);
    terminal_asking("packet is", master, 0x80045438u);
    terminal_writing("data", slave, "hi");
    terminal_reading("packet data", master, 16);
    terminal_command("flush both", slave, 0x540b, 2);
    number("urgent poll", terminal_events(master));
    terminal_reading("flush status", master, 16);
    terminal_command("stop", slave, 0x540a, 0);
    terminal_reading("stop status", master, 16);
    terminal_writing("stopped write", slave, "zz");
    number("stopped poll", terminal_events(slave));
    terminal_command("start", slave, 0x540a, 1);
    terminal_reading("start status", master, 16);
    terminal_writing("ctrl-s", master, "\x13");
    terminal_reading("stop status", master, 16);
    terminal_writing("ctrl-q", master, "\x11");
    terminal_reading("start status", master, 16);
    terminal_command("unpacket", master, 0x5420, (word)&zero);

    // 非行単位の読み。
    terminal_raw(slave, 1, 0);
    terminal_reading("raw empty", slave, 16);
    terminal_raw(slave, 0, 0);
    terminal_reading("nothing", slave, 16);
    terminal_raw(slave, 3, 0);
    terminal_writing("two", master, "xy");
    number("below minimum poll", terminal_events(slave));
    terminal_reading("below minimum", slave, 16);
    int waiting = terminal_slave(0);
    terminal_raw(slave, 0, 1);
    terminal_reading("timed out", waiting, 16);
    terminal_raw(slave, 3, 1);
    terminal_writing("two", master, "pq");
    terminal_reading("between bytes", waiting, 16);
    terminal_raw(slave, 1, 0);
    sword child = fork_process();
    if (child == 0) {
        sword pause[2] = {0, 20000000};
        call3(CALL_NANOSLEEP, (word)pause, 0, 0);
        call3(CALL_WRITE, (word)master, (word)"late", 4);
        leave(0);
    }
    terminal_reading("woken", waiting, 16);
    reap(child);
    call3(SYS_close, (word)waiting, 0, 0);

    // 閉じる。
    terminal_writing("last words", slave, "bye");
    call3(SYS_close, (word)slave, 0, 0);
    number("closed poll", terminal_events(master));
    terminal_reading("remaining", master, 64);
    number("drained poll", terminal_events(master));
    terminal_reading("broken", master, 64);
    terminal_writing("write closed", master, "k\n");
    slave = terminal_slave(PTY_NONBLOCK);
    number("reopened", slave >= 0);
    number("reopened poll", terminal_events(master));
    call3(SYS_close, (word)master, 0, 0);
    number("hung poll", terminal_events(slave));
    terminal_reading("hung read", slave, 16);
    terminal_writing("hung write", slave, "q");
    terminal_command("hung get", slave, 0x5401, (word)settings);
    terminal_command("hung window", slave, 0x5413, (word)seen);
    number("gone", terminal_slave(0));
    call3(SYS_close, (word)slave, 0, 0);
}

// 制御端末とジョブ制御。
#ifdef __aarch64__
enum { CALL_SIGNALS_PENDING = 136, CALL_SETSID = 157, CALL_GETPGID = 155 };
#elif defined(__x86_64__)
enum { CALL_SIGNALS_PENDING = 127, CALL_SETSID = 112, CALL_GETPGID = 121 };
#else
enum { CALL_SIGNALS_PENDING = 176, CALL_SETSID = 66, CALL_GETPGID = 132 };
#endif

// 止めて残っているシグナルを番号の順に書いて、捨てる (無視にすると捨てる)。
static void terminal_signals(const char *name) {
    unsigned long long pending = 0;
    call3(CALL_SIGNALS_PENDING, (word)&pending, 8, 0);
    static word action[8];
    for (int signal = 1; signal <= 31; signal++) {
        if (!(pending >> (signal - 1) & 1)) continue;
        number(name, signal);
        action[0] = 1;
        call4(CALL_SIGACTION, (word)signal, (word)action, 0, 8);
        action[0] = 0;
        call4(CALL_SIGACTION, (word)signal, (word)action, 0, 8);
    }
}

static void terminal_pause(void) {
    sword pause[2] = {0, 30000000};
    call3(CALL_NANOSLEEP, (word)pause, 0, 0);
}

static sword terminal_open_own(void) {
    sword fd = call4(SYS_openat, (word)-100, (word)"/dev/tty", 2, 0);
    number("own terminal", fd < 0 ? fd : 0);
    return fd;
}

// 子を自分のグループにする。`front` なら、そのグループを前面にする。
static sword terminal_job(int slave, int front) {
    sword child = fork_process();
    if (child == 0) {
        static unsigned long long none = 0;
        call3(CALL_SETPGID, 0, 0, 0);
        call4(CALL_SIGPROCMASK, 2, (word)&none, 0, 8);
        // 前面になるはずなら、親が替え終えるのを待つ。
        int group = 0;
        while (front && group != (int)call3(CALL_GETPID, 0, 0, 0)) {
            call3(SYS_ioctl, (word)slave, 0x540f, (word)&group);
            terminal_pause();
        }
        return 0;
    }
    call3(CALL_SETPGID, (word)child, (word)child, 0);
    if (front) {
        int group = (int)child;
        number("to front", call3(SYS_ioctl, (word)slave, 0x5410, (word)&group));
    }
    return child;
}

// 子が止まるか終わるのを待って、様子を書く。止まったものは終わらせる。
static void terminal_ended(sword child) {
    int status = -1;
    wait_for(child, &status, 2);
    number("child status", status);
    if ((status & 0xff) == 0x7f) {
        call3(CALL_KILL, (word)child, 9, 0);
        wait_for(child, &status, 0);
    }
}

static void terminal_front(int slave) {
    int group = (int)call3(CALL_GETPID, 0, 0, 0);
    // 後ろに居るときに前面を替えるので、SIGTTOU を止めている。
    number("front", call3(SYS_ioctl, (word)slave, 0x5410, (word)&group));
}

// `/proc/self/stat` の制御端末の欄: `tty_nr` が端末のものか、`tpgid` が `front` か。
static void terminal_stat(sword front) {
    static char line[1024];
    sword fd = call4(SYS_openat, (word)-100, (word)"/proc/self/stat", 0, 0);
    sword got = call3(CALL_READ, (word)fd, (word)line, sizeof line);
    call3(SYS_close, (word)fd, 0, 0);
    sword at = got - 1;
    while (at > 0 && line[at] != ')') at--;
    // `)` の後の、状態、親、グループ、セッションを飛ばす。
    for (int field = 0; field < 5; field++) {
        while (at < got && line[at] != ' ') at++;
        at++;
    }
    sword values[2] = {0, 0};
    for (int index = 0; index < 2; index++) {
        sword sign = 1;
        if (line[at] == '-') sign = -1, at++;
        while (at < got && line[at] != ' ') values[index] = values[index] * 10 + (line[at++] - '0');
        values[index] *= sign;
        at++;
    }
    number("stat terminal", values[0] >> 8);
    number("stat front", values[1] < 0 ? values[1] : values[1] == front);
}

static void terminal_leader(void) {
    // SIGHUP、SIGINT、SIGQUIT、SIGCONT、SIGTTOU、SIGWINCH を止めて、残ったものを読む。
    static unsigned long long held = 1ull << 0 | 1ull << 1 | 1ull << 2 | 1ull << 17 | 1ull << 21 | 1ull << 27;
    number("block", call4(CALL_SIGPROCMASK, 0, (word)&held, 0, 8));
    number("session", call3(CALL_SETSID, 0, 0, 0) == call3(CALL_GETPID, 0, 0, 0));
    int me = (int)call3(CALL_GETPID, 0, 0, 0);
    terminal_open_own();
    int master = terminal_master();
    int zero = 0, value = -1;
    terminal_command("unlock", master, 0x40045431u, (word)&zero);
    int slave = terminal_slave(0);
    terminal_asking("no foreground", slave, 0x540f);
    terminal_asking("master foreground", master, 0x540f);
    terminal_asking("no session", slave, 0x5429);
    terminal_asking("master session", master, 0x5429);
    terminal_command("claim", slave, 0x540e, 0);
    terminal_command("claim again", slave, 0x540e, 0);
    number("asked", call3(SYS_ioctl, (word)slave, 0x540f, (word)&value));
    number("mine", value == me);
    number("asked", call3(SYS_ioctl, (word)master, 0x540f, (word)&value));
    number("mine", value == me);
    number("asked", call3(SYS_ioctl, (word)slave, 0x5429, (word)&value));
    number("mine", value == me);
    number("asked", call3(SYS_ioctl, (word)master, 0x5429, (word)&value));
    number("mine", value == me);
    terminal_stat(me);
    sword own = terminal_open_own();
    static unsigned char room[256];
    number("stat", call3(CALL_FSTAT, (word)own, (word)room, 0));
    call3(SYS_close, (word)own, 0, 0);
    int bad = 999999;
    terminal_command("missing group", slave, 0x5410, (word)&bad);
    bad = -1;
    terminal_command("negative group", slave, 0x5410, (word)&bad);
    bad = (int)call3(CALL_GETPGID, (word)call3(CALL_GETPPID, 0, 0, 0), 0, 0);
    terminal_command("other session", slave, 0x5410, (word)&bad);

    static unsigned short window[4] = {5, 6, 0, 0};
    terminal_command("resize", master, 0x5414, (word)window);
    terminal_signals("after resize");
    terminal_command("resize same", slave, 0x5414, (word)window);
    terminal_signals("after same");
    terminal_writing("interrupt", master, "\x03");
    terminal_signals("after ctrl-c");
    terminal_writing("quit", master, "\x1c");
    terminal_signals("after ctrl-backslash");

    // 前面の子は、打たれた字のシグナルを受ける。
    static const char *const keys[] = {"\x03", "\x1a"};
    for (word at = 0; at < 2; at++) {
        sword child = terminal_job(slave, 1);
        if (child == 0) {
            static char data[16];
            call3(CALL_READ, (word)slave, (word)data, 16);
            leave(9);
        }
        terminal_pause();
        terminal_writing("key", master, keys[at]);
        terminal_ended(child);
        terminal_front(slave);
    }

    // 後ろの子は、読むと SIGTTIN、設定を替えると SIGTTOU で止まる。
    for (word at = 0; at < 3; at++) {
        sword child = terminal_job(slave, 0);
        if (child == 0) {
            static unsigned char settings[36];
            if (at == 0) {
                static char data[16];
                call3(CALL_READ, (word)slave, (word)data, 16);
            } else if (at == 1) {
                call3(SYS_ioctl, (word)slave, 0x5401, (word)settings);
                call3(SYS_ioctl, (word)slave, 0x5402, (word)settings);
            } else {
                // `TOSTOP`。
                call3(SYS_ioctl, (word)slave, 0x5401, (word)settings);
                settings[13] |= 1;
                static unsigned long long output = 1ull << 21;
                call4(CALL_SIGPROCMASK, 0, (word)&output, 0, 8);
                call3(SYS_ioctl, (word)slave, 0x5402, (word)settings);
                call4(CALL_SIGPROCMASK, 1, (word)&output, 0, 8);
                call3(CALL_WRITE, (word)slave, (word)"x", 1);
            }
            leave(9);
        }
        terminal_ended(child);
    }

    // 受けられない子は、読みが EIO で、書きは通る。
    sword child = terminal_job(slave, 0);
    if (child == 0) {
        static unsigned long long deaf = 1ull << 20 | 1ull << 21;
        static char data[16];
        call4(CALL_SIGPROCMASK, 0, (word)&deaf, 0, 8);
        terminal_reading("deaf read", slave, 16);
        number("deaf write", call3(CALL_WRITE, (word)slave, (word)data, 0));
        terminal_command("deaf flush", slave, 0x540b, 0);
        leave(9);
    }
    terminal_ended(child);
    terminal_signals("before release");

    terminal_command("release", slave, 0x5422, 0);
    terminal_stat(me);
    terminal_signals("after release");
    terminal_open_own();
    terminal_asking("released foreground", slave, 0x540f);
    terminal_command("release again", slave, 0x5422, 0);
    int again = (int)call4(SYS_openat, (word)-100, (word)terminal_path, 2, 0);
    number("asked", call3(SYS_ioctl, (word)again, 0x5429, (word)&value));
    number("taken by open", value == me);
    call3(SYS_close, (word)master, 0, 0);
    terminal_signals("after hangup");
    terminal_reading("hung read", slave, 16);
    terminal_open_own();
    terminal_asking("hung foreground", slave, 0x540f);
}

// セッションの長が終わると、前面のグループに SIGHUP が届く。
static void terminal_leaving(void) {
    call3(CALL_SETSID, 0, 0, 0);
    int master = terminal_master();
    int zero = 0;
    terminal_command("unlock", master, 0x40045431u, (word)&zero);
    int slave = (int)call4(SYS_openat, (word)-100, (word)terminal_path, 2, 0);
    static unsigned long long held = 1ull << 0 | 1ull << 17;
    call4(CALL_SIGPROCMASK, 0, (word)&held, 0, 8);
    sword child = fork_process();
    if (child == 0) {
        call3(CALL_SETPGID, 0, 0, 0);
        sword pause[2] = {0, 100000000};
        call3(CALL_NANOSLEEP, (word)pause, 0, 0);
        terminal_signals("orphan");
        sword own = call4(SYS_openat, (word)-100, (word)"/dev/tty", 2, 0);
        number("orphan terminal", own < 0 ? own : 0);
        leave(0);
    }
    call3(CALL_SETPGID, (word)child, (word)child, 0);
    int group = (int)child;
    static unsigned long long output = 1ull << 21;
    call4(CALL_SIGPROCMASK, 0, (word)&output, 0, 8);
    number("to front", call3(SYS_ioctl, (word)slave, 0x5410, (word)&group));
}

static void terminal_jobs(void) {
    void (*const parts[])(void) = {terminal_leader, terminal_leaving};
    for (word at = 0; at < 2; at++) {
        sword child = fork_process();
        if (child == 0) {
            parts[at]();
            leave(0);
        }
        reap(child);
        sword pause[2] = {0, 300000000};
        call3(CALL_NANOSLEEP, (word)pause, 0, 0);
    }
}

// IPv6 の無い機械 (`ipv6.disable=1`) の AF_INET6。
static void inet6(void) {
    static const word asked[][2] = {{1, 0}, {1, 6}, {2, 17}, {3, 58}, {4, 0}, {1, 999}, {1 | 04000, 0}, {11, 0}, {1 | 0x10, 0}};
    for (word i = 0; i < sizeof asked / sizeof *asked; i++) number("socket", call3(CALL_SOCKET, 10, asked[i][0], asked[i][1]));
    int ends[2] = {-7, -7};
    number("pair", call4(CALL_SOCKETPAIR, 10, 1, 0, (word)ends));
    number("unwritable", call4(CALL_SOCKETPAIR, 10, 1, 0, 16));
}

static void sockets(void) {
    // 実機では、起動した側の開いたものを受け継ぎうるので、標準入出力の他を閉じる。
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    call3(CALL_CHDIR, (word) "/tmp", 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_closed", 0);
    sword made = call4(CALL_OPENAT, (word)-100, (word) "/tmp/sake_socket", 0101, 0600);
    call3(CALL_CLOSE, (word)made, 0, 0);
    made = call4(CALL_OPENAT, (word)-100, (word) "/tmp/sake_closed", 0101, 0400);
    call3(CALL_CLOSE, (word)made, 0, 0);
    unconnected("stream", 1);
    unconnected("datagram", 2);
    unconnected("raw", 3);
    unconnected("packet", 5);
    sword flagged = call3(CALL_SOCKET, 1, 1 | 04000 | 02000000, 1);
    number("flagged", flagged >= 0);
    number("descriptor flags", call3(CALL_FCNTL, (word)flagged, 1, 0));
    number("status flags", call3(CALL_FCNTL, (word)flagged, 3, 0));
    number("unknown kind", call3(CALL_SOCKET, 1, 4, 0));
    number("kind past", call3(CALL_SOCKET, 1, 11, 0));
    number("unknown flag", call3(CALL_SOCKET, 1, 1 | 0x10, 0));
    number("unknown protocol", call3(CALL_SOCKET, 1, 1, 2));
    number("unknown family", call3(CALL_SOCKET, 46, 1, 0));
    // AF_UNIX のソケットの設定は SOL_SOCKET だけ。他の階層は EOPNOTSUPP (IPPROTO_TCP の TCP_NODELAY、IPPROTO_IP、IPPROTO_IPV6)。
    static const int levels[] = {6, 0, 41};
    for (int i = 0; i < 3; i++) {
        int value = 1;
        u32 length = sizeof value;
        number("other level set", six(CALL_SETSOCKOPT, (word)flagged, (word)levels[i], 1, (word)&value, sizeof value, 0));
        number("other level get", six(CALL_GETSOCKOPT, (word)flagged, (word)levels[i], 1, (word)&value, (word)&length, 0));
    }
    number("other level, not a socket", six(CALL_SETSOCKOPT, 1, 6, 1, (word)"", 4, 0));
    joined("nothing open", 90, 1, "/tmp/sake_none", 110);
    joined("not a socket", 1, 1, "/tmp/sake_none", 110);
    number("not a socket, too long", call3(CALL_CONNECT, 1, (word) "", 129));
#ifdef __i386__
    static word arguments[3] = {1, 1, 0};
    sword old = call3(CALL_SOCKETS, 1, (word)arguments, 0);
    number("through socketcall", old >= 0);
    static struct local_name at = {1, "/tmp/sake_none"};
    arguments[0] = (word)old, arguments[1] = (word)&at, arguments[2] = sizeof at;
    number("joined through socketcall", call3(CALL_SOCKETS, 3, (word)arguments, 0));
    number("no such call", call3(CALL_SOCKETS, 0, (word)arguments, 0));
    number("past the calls", call3(CALL_SOCKETS, 21, (word)arguments, 0));
    number("unreadable arguments", call3(CALL_SOCKETS, 1, 16, 0));
#endif
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_socket", 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_closed", 0);
}

static void descriptors(void) {
    static char path[64], buffer[64];
    // 実機では、起動した側の開いたものを受け継ぎうるので、標準入出力の他を閉じる。
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword file = call4(CALL_OPENAT, (word)-100, (word) "/tmp/sake_fd", 0102, 0600);
    number("made", file >= 0);
    call3(SYS_write, (word)file, (word) "hello\n", 6);
    sword null = open_path("/dev/null", 1);
    sword directory = open_path("/dev", PATH_DIRECTORY);
    descriptors_listed();
    linked("file", file);
    linked("null", null);
    linked("directory", directory);
    linked("read end", ends[0]);
    linked("write end", ends[1]);
    linked("closed", 90);
    descriptor_path(path, file);
    described(path, 0x100);
    described(path, 0);
    descriptor_path(path, ends[0]);
    described(path, 0x100);
    described(path, 0);
    descriptor_path(path, null);
    described(path, 0x100);
    // 開き直しは、位置が始めの新しい開いたもの。
    descriptor_path(path, file);
    sword again = open_path(path, 0);
    number("again", again >= 0);
    number("from the start", call3(CALL_READ, (word)again, (word)buffer, sizeof buffer));
    number("position kept", call3(CALL_LSEEK, (word)file, 0, 1));
    descriptor_path(path, ends[1]);
    sword writer = open_path(path, 1);
    number("writer", writer >= 0);
    number("wrote", call3(SYS_write, (word)writer, (word) "piped", 5));
    number("read", call3(CALL_READ, (word)ends[0], (word)buffer, sizeof buffer));
    descriptor_path(path, ends[0]);
    sword reader = open_path(path, 0);
    number("reader", reader >= 0);
    call3(CALL_CLOSE, (word)ends[0], 0, 0);
    number("still read", call3(SYS_write, (word)ends[1], (word) "x", 1));
    number("got", call3(CALL_READ, (word)reader, (word)buffer, sizeof buffer));
    descriptor_path(path, directory);
    number("into the directory", open_path("/proc/self/fd/0/x", 0));
    static char inside[80];
    word used = 0;
    while (path[used]) inside[used] = path[used], used++;
    for (const char *tail = "/null"; *tail; tail++) inside[used++] = *tail;
    inside[used] = 0;
    number("through", open_path(inside, 0) >= 0);
    // 名前を付け替えて、消す。
    number("renamed", call3(CALL_UNLINKAT, (word)-100, (word) "/tmp/sake_fd", 0));
    linked("deleted", file);
    number("through deleted", open_path("/proc/self/fd/99", 0));
    int parts[2];
    call3(CALL_PIPE, (word)parts, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        char byte;
        call3(CALL_CLOSE, (word)file, 0, 0);
        call3(CALL_READ, (word)parts[0], (word)&byte, 1);
        leave(0);
    }
    pause_for(100);
    proc_path(path, child, "/fd/0");
    number("child", call4(CALL_READLINKAT, (word)-100, (word)path, (word)buffer, sizeof buffer) > 0);
    call3(SYS_write, (word)parts[1], (word) "x", 1);
    pause_for(100);
    number("ended", call4(CALL_READLINKAT, (word)-100, (word)path, (word)buffer, sizeof buffer));
    reap(child);
    number("gone", call4(CALL_READLINKAT, (word)-100, (word)path, (word)buffer, sizeof buffer));
}

// `/dev/fd` と標準入出力の名前は、`/proc/self/fd` へのリンク。
static void device_links(void) {
    static const char *const names[] = {"/dev/fd", "/dev/stdin", "/dev/stdout", "/dev/stderr"};
    static char buffer[64];
    for (word i = 0; i < sizeof names / sizeof *names; i++) {
        sword got = call4(CALL_READLINKAT, (word)-100, (word)names[i], (word)buffer, sizeof buffer);
        number("link", got);
        if (got > 0) put(buffer, (word)got), text("\n");
        described(names[i], 0x100);
    }
    call3(CALL_CLOSE, 0, 0, 0);
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("standard input", ends[0]);
    sword input = open_path("/dev/stdin", 0);
    number("opened", input >= 0);
    call3(SYS_write, (word)ends[1], (word) "typed", 5);
    number("read", call3(CALL_READ, (word)input, (word)buffer, sizeof buffer));
    sword same_end = open_path("/dev/fd/0", 0);
    number("by number", same_end >= 0);
    sword output = open_path("/dev/stdout", 1);
    number("standard output", output >= 0);
    call3(SYS_write, (word)output, (word) "through the name\n", 17);
}

// プロセス `pid` の `/proc/<番号>/status` を読む。
static const char *report_of(sword pid) {
    static char path[64], all[4096];
    proc_path(path, pid, "/status");
    word used = whole_of(path, all, sizeof all - 1);
    all[used] = 0;
    return all;
}

// `all` の中の、欄 `label` の行の値の所。無ければ 0。
static const char *field(const char *all, const char *label) {
    while (*all) {
        word i = 0;
        while (label[i] && all[i] == label[i]) i++;
        if (!label[i] && all[i] == ':') return all + i + 2;
        while (*all && *all++ != '\n') {}
    }
    return 0;
}

// 欄 `labels` の行をそのまま示す。
static void fields(const char *all, const char *const *labels, word count) {
    for (word i = 0; i < count; i++) {
        const char *value = field(all, labels[i]);
        word name = 0;
        while (labels[i][name]) name++;
        put(labels[i], name);
        if (!value) {
            text(" missing\n");
            continue;
        }
        word length = 0;
        while (value[length] && value[length] != '\n') length++;
        put(" ", 1);
        put(value, length);
        put("\n", 1);
    }
}

// 欄 `label` の数。
static sword count_of(const char *all, const char *label) {
    const char *value = field(all, label);
    if (!value) return -1;
    while (*value == ' ' || *value == '\t') value++;
    sword found = 0;
    while (*value >= '0' && *value <= '9') found = found * 10 + (*value++ - '0');
    return found;
}

static void reported(void) {
    static const char *const same[] = {"Name", "Umask", "State", "Ngid", "TracerPid", "FDSize", "Kthread", "Threads", "SigPnd", "ShdPnd", "SigBlk", "SigIgn", "SigCgt", "CapInh", "CapPrm", "CapEff", "CapAmb", "NoNewPrivs", "Seccomp", "Seccomp_filters", "VmLck", "VmPin", "VmSwap", "HugetlbPages", "CoreDumping"};
    static const char *const ended[] = {"Name", "Umask", "State", "FDSize", "VmSize", "Threads", "SigPnd", "SigBlk"};
    static word action[8];
    enum { USR1 = 10, USR2 = 12, BYTES = 4 << 20 };
    sword self = call3(CALL_GETPID, 0, 0, 0);
    call3(CALL_UMASK, 027, 0, 0);
    action[0] = 1;
    call4(CALL_SIGACTION, USR2, (word)action, 0, 8);
    static word mask[2] = {1u << (USR1 - 1)};
    call4(CALL_SIGPROCMASK, 0, (word)mask, 0, 8);
    call3(CALL_KILL, (word)self, USR1, 0);
    const char *all = report_of(self);
    fields(all, same, sizeof same / sizeof *same);
    number("same group", count_of(all, "Tgid") == self && count_of(all, "Pid") == self);
    number("parent", count_of(all, "PPid") == call3(CALL_GETPPID, 0, 0, 0));
    number("queued", count_of(all, "SigQ") >= 1);
    // 置いて外すと、今の量は戻り、最大は残る。
    sword size = count_of(all, "VmSize"), data = count_of(all, "VmData"), held = count_of(all, "VmRSS");
    volatile char *room = (char *)map(0, BYTES, 3, 0x22, (word)-1);
    for (word at = 0; at < BYTES; at += PAGE) room[at] = 1;
    all = report_of(self);
    number("size grew", count_of(all, "VmSize") - size);
    number("data grew", count_of(all, "VmData") - data);
    number("resident grew", count_of(all, "VmRSS") - held >= 3000);
    call3(CALL_MUNMAP, (word)room, BYTES, 0);
    all = report_of(self);
    number("size back", count_of(all, "VmSize") - size);
    number("peak kept", count_of(all, "VmPeak") - size >= 4096);
    number("most kept", count_of(all, "VmHWM") - count_of(all, "VmRSS") >= 3000);
    number("tables", count_of(all, "VmPTE") > 0);
    // 記述子の表は広がり、縮まない。
    call3(CALL_DUP3, 1, 200, 0);
    call3(CALL_CLOSE, 200, 0, 0);
    number("table", count_of(report_of(self), "FDSize"));
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        char byte;
        number("child table", count_of(report_of(call3(CALL_GETPID, 0, 0, 0)), "FDSize"));
        call3(CALL_READ, (word)ends[0], (word)&byte, 1);
        leave(0);
    }
    pause_for(200);
    all = report_of(child);
    fields(all, same, 3);
    number("child pending", field(all, "ShdPnd")[15] == '0');
    number("switched", count_of(all, "voluntary_ctxt_switches") > 0);
    call3(SYS_write, (word)ends[1], (word) "x", 1);
    pause_for(200);
    fields(report_of(child), ended, sizeof ended / sizeof *ended);
    reap(child);
    number("gone", report_of(child)[0] == 0);
}

// 記述子の表の大きさは受け継ぐので、他を閉じて写したプロセスで調べる。
static void reports_on_processes(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    sword child = fork_process();
    if (child == 0) {
        reported();
        leave(0);
    }
    reap(child);
}

// 居ないプロセスの `/proc` の名前への答え。
static void absent(void) {
    static const char *const paths[] = {"/proc/99999999", "/proc/99999999/stat", "/proc/99999999/cmdline", "/proc/007", "/proc/4294967296", "/proc/99999999/fd/0"};
    static char answer[256];
    for (word i = 0; i < sizeof paths / sizeof *paths; i++) {
        number("open", call4(CALL_OPENAT, (word)-100, (word)paths[i], 0, 0));
        number("statx", call5(CALL_STATX, (word)-100, (word)paths[i], 0, 0x7ff, (word)answer));
    }
    // 受け取った子の名前も無くなる。
    sword child = fork_process();
    if (child == 0) leave(0);
    reap(child);
    static char name[32] = "/proc/";
    word used = 6, digits = 0;
    for (sword left = child; left; left /= 10) digits++;
    for (sword left = child, at = used + digits; left; left /= 10) name[--at] = (char)('0' + left % 10);
    number("reaped", call4(CALL_OPENAT, (word)-100, (word)name, 0, 0));
}

// /proc/stat の行の始めの語と、欄の数。CPU ごとの行は数が機械で違うので、cpu0 だけ。
static void statistics(void) {
    static char text[65536];
    sword fd = call4(CALL_OPENAT, (word)-100, (word) "/proc/stat", 0, 0);
    sword length = 0, got;
    while ((got = call3(CALL_READ, (word)fd, (word)(text + length), sizeof text - (word)length)) > 0) length += got;
    sword start = 0;
    for (sword at = 0; at < length; at++) {
        if (text[at] != '\n') continue;
        sword word_end = start;
        while (word_end < at && text[word_end] != ' ') word_end++;
        int other_cpu = word_end - start > 3 && text[start] == 'c' && text[start + 1] == 'p' && text[start + 2] == 'u' && !(word_end - start == 4 && text[start + 3] == '0');
        sword fields = 0;
        for (sword i = start + 1; i <= at; i++) fields += (text[i] == ' ' || text[i] == '\n') && text[i - 1] != ' ';
        if (!other_cpu) {
            put(text + start, (word)(word_end - start));
            put("\n", 1);
            // (割り込みの欄の数は機械で違う)
            if (text[start] == 'c' && text[start + 1] == 'p') number("fields", fields);
        }
        start = at + 1;
    }
}

// 変わらない `/proc` のファイル。中身は機械で違うので、始めの語と、知っている行の有無だけ。
static void fixed_files(void) {
    // (`/proc/modules` は、モジュールの無いカーネルには無いので、比べない)
    static const char *const paths[] = {"/proc/version", "/proc/filesystems"};
    static char text[65536];
    for (word i = 0; i < sizeof paths / sizeof *paths; i++) {
        sword fd = call4(CALL_OPENAT, (word)-100, (word)paths[i], 0, 0);
        number("open", fd >= 0);
        sword length = 0, got;
        while ((got = call3(CALL_READ, (word)fd, (word)(text + length), sizeof text - (word)length)) > 0) length += got;
        number("end", got);
        if (i == 0) put(text, 14);
        if (i == 1) {
            static const char wanted[] = "nodev\tproc\n";
            int found = 0;
            for (sword at = 0; at + 11 <= length; at++) {
                word same_bytes = 0;
                while (same_bytes < 11 && text[at + (sword)same_bytes] == wanted[same_bytes]) same_bytes++;
                found |= same_bytes == 11;
            }
            number("proc", found);
        }
    }
    put("\n", 1);
}

// `mountinfo` の並ぶ所: 装置の番号が `statx` の答えと合う。所の数と番号は機械で違う。
static void mount_table(void) {
    static const char *const points[] = {"/", "/proc", "/dev", "/dev/shm"};
    static char table[65536];
    static unsigned char answer[256];
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word) "/proc/self/mountinfo", 0, 0);
    number("open", fd >= 0);
    word used = 0;
    sword got;
    while ((got = call3(CALL_READ, (word)fd, (word)(table + used), sizeof table - 1 - used)) > 0) used += (word)got;
    table[used] = 0;
    number("end", got);
    for (word i = 0; i < sizeof points / sizeof *points; i++) {
        sword found = 0, major = -1, minor = -1;
        for (const char *line = table; *line;) {
            const char *at = line;
            for (int spaces = 0; spaces < 2; at++) spaces += *at == ' ';
            sword first = 0, second = 0;
            while (*at != ':') first = first * 10 + (*at++ - '0');
            for (at++; *at != ' '; at++) second = second * 10 + (*at - '0');
            for (at++; *at != ' '; at++) {}
            const char *point = points[i];
            for (at++; *point && *at == *point; at++) point++;
            // (重ねて繋いだ所は、後の行が見える)
            if (!*point && *at == ' ') found = 1, major = first, minor = second;
            while (*line++ != '\n') {}
        }
        number("listed", found);
        number("statx", call5(CALL_STATX, (word)-100, (word)points[i], 0, 0x7ff, (word)answer));
        number("major", *(unsigned *)(answer + 136) == (unsigned)major);
        number("minor", *(unsigned *)(answer + 140) == (unsigned)minor);
        number("directory", (*(unsigned short *)(answer + 28) & 0xf000) == 0x4000);
    }
}

// `uname` と同じ名前を書く設定と、経路の表の見出し。
struct mapped_line { word start, end, offset, inode, column; char rights[5], name[128]; int found; };

static char maps_text[65536];

static word hex_of(const char **at) {
    word value = 0;
    for (;; (*at)++) {
        char letter = **at;
        if (letter >= '0' && letter <= '9') value = value * 16 + (word)(letter - '0');
        else if (letter >= 'a' && letter <= 'f') value = value * 16 + (word)(letter - 'a' + 10);
        else return value;
    }
}

// `/proc/self/maps` の、`at` を含む行。
static const struct mapped_line *line_of(word at) {
    static struct mapped_line line;
    int fd = (int)call4(CALL_OPENAT, (word)-100, (word) "/proc/self/maps", 0, 0);
    word used = 0;
    sword got;
    while ((got = call3(CALL_READ, (word)fd, (word)(maps_text + used), sizeof maps_text - 1 - used)) > 0) used += (word)got;
    call3(CALL_CLOSE, (word)fd, 0, 0);
    maps_text[used] = 0;
    line.found = 0;
    for (const char *from = maps_text; *from;) {
        const char *begin = from;
        word start = hex_of(&from);
        from++;
        word end = hex_of(&from);
        from++;
        const char *rights = from;
        from += 5;
        word offset = hex_of(&from);
        from++;
        while (*from != ' ') from++;
        from++;
        word inode = 0;
        while (*from >= '0' && *from <= '9') inode = inode * 10 + (word)(*from++ - '0');
        while (*from == ' ') from++;
        word column = (word)(from - begin);
        word length = 0;
        while (from[length] != '\n') length++;
        if (at >= start && at < end) {
            line.start = start, line.end = end, line.offset = offset, line.inode = inode, line.column = column, line.found = 1;
            for (int i = 0; i < 4; i++) line.rights[i] = rights[i];
            line.rights[4] = 0;
            word kept = length < sizeof line.name - 1 ? length : sizeof line.name - 1;
            for (word i = 0; i < kept; i++) line.name[i] = from[i];
            line.name[kept] = 0;
        }
        from += length + 1;
    }
    return &line;
}

// 名前の最後の `/` の後。
static const char *last_part(const char *name) {
    const char *part = name;
    for (const char *at = name; *at; at++)
        if (*at == '/') part = at + 1;
    return part;
}

static void line_facts(const char *title, const struct mapped_line *line) {
    text(title);
    text(" ");
    if (!line->found) {
        text("absent\n");
        return;
    }
    text(line->rights);
    text("\n");
    number("named column", line->name[0] ? (sword)line->column : 0);
}

static sword number_of_open(int fd) {
    static unsigned char status[256];
    call5(CALL_STATX, (word)fd, (word) "", 0x1000, 0x7ff, (word)status);
    return (sword)*(unsigned long long *)(status + 32);
}

static void mapped_files(void) {
    for (word fd = 3; fd < 1024; fd++) call3(CALL_CLOSE, fd, 0, 0);
    static char content[12288];
    for (word i = 0; i < sizeof content; i++) content[i] = (char)('a' + i / 4096);

    // 自分の命令の所: 実行ファイルの、位置の合った中身が見える。
    word code = (word)&mapped_files;
    const struct mapped_line *line = line_of(code);
    line_facts("code", line);
    int exe = (int)call4(CALL_OPENAT, (word)-100, (word) "/proc/self/exe", 0, 0);
    number("code inode", line->inode == (word)number_of_open(exe));
    unsigned char byte = 0;
    call5(CALL_PREAD, (word)exe, (word)&byte, 1, line->offset + (code - line->start), 0);
    number("code byte", byte == *(unsigned char *)code);
    call3(CALL_CLOSE, (word)exe, 0, 0);

    int local = 0;
    line = line_of((word)&local);
    line_facts("stack", line);
    number("stack name", same(line->name, "[stack]"));

    word top = (word)call3(CALL_BRK, 0, 0, 0);
    call3(CALL_BRK, top + 8192, 0, 0);
    line = line_of(top + 100);
    line_facts("heap", line);
    number("heap name", same(line->name, "[heap]"));

    word anonymous = pages(3, 3, 0x22);
    line = line_of(anonymous + PAGE);
    line_facts("anonymous", line);
    number("anonymous unnamed", !line->name[0] && !line->inode && !line->offset);
    call3(CALL_MUNMAP, anonymous + PAGE, PAGE, 0);
    line_facts("hole", line_of(anonymous + PAGE));
    line = line_of(anonymous);
    number("cut", line->end == anonymous + PAGE);

    int file = (int)call4(CALL_OPENAT, (word)-100, (word) "mapped-view", 0102 | 01000, 0600);
    call3(CALL_WRITE, (word)file, (word)content, sizeof content);
    word view = (word)six(CALL_MMAP, 0, 8192, 1, 2, (word)file, 1);
    line = line_of(view + PAGE);
    line_facts("file", line);
    number("file name", same(last_part(line->name), "mapped-view"));
    number("file offset", (sword)line->offset);
    number("file inode", line->inode == (word)number_of_open(file));
    number("file length", (sword)(line->end - line->start));
    call3(CALL_MPROTECT, view + PAGE, PAGE, 3);
    line = line_of(view + PAGE);
    line_facts("split", line);
    number("split offset", (sword)line->offset);
    call4(CALL_LINKAT, (word)-100, (word) "mapped-view", (word)-100, (word) "mapped-view-other");
    call3(CALL_UNLINKAT, (word)-100, (word) "mapped-view", 0);
    line = line_of(view);
    number("unlinked", same(last_part(line->name), "mapped-view (deleted)"));
    call3(CALL_CLOSE, (word)file, 0, 0);
    call3(CALL_UNLINKAT, (word)-100, (word) "mapped-view-other", 0);

    static char limit[32];
    static const char *const numbers[] = {"/proc/sys/kernel/ngroups_max", "/proc/sys/kernel/cap_last_cap"};
    for (word i = 0; i < 2; i++) {
        int fd = (int)call4(CALL_OPENAT, (word)-100, (word)numbers[i], 0, 0);
        sword length = call3(CALL_READ, (word)fd, (word)limit, sizeof limit);
        put(limit, length > 0 ? (word)length : 0);
        call3(CALL_CLOSE, (word)fd, 0, 0);
    }
    // PR_GET_KEEPCAPS (7)・PR_SET_KEEPCAPS (8)・PR_GET_SECUREBITS (27)・PR_CAP_AMBIENT (47)。
    static const int asked[][3] = { {27, 0, 0}, {7, 0, 0}, {8, 2, 0}, {8, 1, 0}, {7, 0, 0}, {8, 0, 0}, {7, 0, 0},
        {47, 1, 0}, {47, 1, 40}, {47, 1, 41}, {47, 2, 0}, {47, 3, 0}, {47, 3, 99}, {47, 4, 0}, {47, 4, 1}, {47, 5, 0}, {47, 0, 0} };
    for (word i = 0; i < sizeof asked / sizeof *asked; i++) {
        number("prctl", call5(CALL_PRCTL, (word)asked[i][0], (word)asked[i][1], (word)asked[i][2], 0, 0));
    }
    // FS_IOC_FIEMAP は、置き場所を答えないファイルシステムでは EOPNOTSUPP。
    static char extents[64];
    int null_device = (int)call4(CALL_OPENAT, (word)-100, (word) "/dev/null", 0, 0);
    number("fiemap", call3(CALL_IOCTL, (word)null_device, 0xC020660B, (word)extents));
    number("fiemap address", call3(CALL_IOCTL, (word)null_device, 0xC020660B, 0));
    call3(CALL_CLOSE, (word)null_device, 0, 0);
}

static void system_files(void) {
    static const char *const paths[] = {"/proc/sys/kernel/ostype", "/proc/sys/kernel/hostname", "/proc/sys/kernel/osrelease", "/proc/sys/kernel/version", 0, "/proc/sys/kernel/domainname", "/proc/partitions", "/proc/net/route", "/proc/net/dev"};
    static char names[6 * 65];
    static char answer[256];
    static char text[4096];
    number("uname", call3(CALL_UNAME, (word)names, 0, 0));
    for (word i = 0; i < sizeof paths / sizeof *paths; i++) {
        if (!paths[i]) continue;
        number("statx", call5(CALL_STATX, (word)-100, (word)paths[i], 0, 0x7ff, (word)answer));
        number("mode", *(unsigned short *)(answer + 28));
        number("owner", *(unsigned int *)(answer + 20));
        number("size", *(unsigned int *)(answer + 40));
        number("write", call4(CALL_OPENAT, (word)-100, (word)paths[i], 1, 0));
        sword fd = call4(CALL_OPENAT, (word)-100, (word)paths[i], 0, 0);
        number("open", fd >= 0);
        sword length = call3(CALL_READ, (word)fd, (word)text, sizeof text);
        if (i < 6) {
            // 中身は機械で違うので、`uname` の同じ欄と比べる。
            const char *name = names + 65 * i;
            sword at = 0;
            while (name[at] && at < length && name[at] == text[at]) at++;
            number("same", !name[at] && at + 1 == length && text[at] == '\n');
        }
        // 経路の表は見出し (1 行)、口の数え上げは見出し (2 行) だけがどの機械でも同じ。
        if (i == 7 || i == 8) {
            sword end = 0;
            for (word line = 6; line < i; line++) {
                while (end < length && text[end] != '\n') end++;
                end += end < length;
            }
            put(text, (word)end);
        }
        call3(CALL_CLOSE, (word)fd, 0, 0);
    }
}

// `/proc/sys` の下の、ディレクトリと設定のファイル。
static void settings(void) {
    static const char *const paths[] = {"/proc/sys", "/proc/sys/kernel", "/proc/sys/kernel/tainted"};
    static char answer[256];
    for (word i = 0; i < sizeof paths / sizeof *paths; i++) {
        number("statx", call5(CALL_STATX, (word)-100, (word)paths[i], 0, 0x7ff, (word)answer));
        number("mode", *(unsigned short *)(answer + 28));
        number("links", *(unsigned int *)(answer + 16));
        number("size", *(unsigned int *)(answer + 40));
    }
    sword fd = call4(CALL_OPENAT, (word)-100, (word)paths[2], 0, 0);
    sword length = call3(CALL_READ, (word)fd, (word)answer, sizeof answer);
    number("line", length > 1 && answer[length - 1] == '\n');
    number("written", call4(CALL_OPENAT, (word)-100, (word)paths[2], 1, 0));
}

// 6 個の引数のシステムコール。
static sword six(word number, word a, word b, word c, word d, word e, word f) {
#ifndef __i386__
    return call6(number, a, b, c, d, e, f);
#else
    // (6 番目は ebp で渡す)
    const word with[7] = {number, a, b, c, d, e, f};
    const word *at = with;
    sword result;
    __asm__ volatile("push %%ebp\n mov 24(%%edi), %%ebp\n mov (%%edi), %%eax\n mov 20(%%edi), %%edi\n int $0x80\n pop %%ebp"
                     : "=a"(result), "+D"(at) : "b"(with[1]), "c"(with[2]), "d"(with[3]), "S"(with[4]) : "memory", "cc");
    return result;
#endif
}

// fallocate の結果の長さと塊の数と、置いてある所。
static void allocation(const char *name, sword fd, sword result) {
    static char answer[256];
    number(name, result);
    call5(CALL_STATX, (word)fd, (word) "", 0x1000, 0x7ff, (word)answer);
    number("size", *(unsigned int *)(answer + 40));
    number("blocks", *(unsigned int *)(answer + 48));
    number("data", call3(SYS_lseek, (word)fd, 0, 3));
    number("hole", call3(SYS_lseek, (word)fd, 0, 4));
}

static sword allocate(sword fd, word mode, long long offset, long long length) {
#ifndef __i386__
    return call4(CALL_FALLOCATE, (word)fd, mode, (word)offset, (word)length);
#else
    // (32 ビットでは、位置と長さは二つの引数)
    return six(CALL_FALLOCATE, (word)fd, mode, (word)offset, (word)(offset >> 32), (word)length, (word)(length >> 32));
#endif
}

static void allocations(void) {
    // 塊の取り方はファイルシステムで違う。sake の根は tmpfs なので、実機でも tmpfs で比べる。
    static word volume[32];
#ifndef __i386__
    call3(CALL_STATFS, (word) ".", (word)volume, 0);
#else
    call3(CALL_STATFS, (word) ".", 84, (word)volume);
#endif
    if (volume[0] != 0x01021994) call3(SYS_chdir, (word) "/dev/shm", 0, 0);
    static const char name[] = "sake-linux-allocations";
    sword fd = call4(CALL_OPENAT, (word)-100, (word)name, 01102, 0600);
    allocation("reserved", fd, allocate(fd, 0, 100, 10000));
    allocation("kept", fd, allocate(fd, 1, 40000, 1));
    allocation("again", fd, allocate(fd, 0, 4096, 4096));
    allocation("cut", fd, call3(CALL_FTRUNCATE, (word)fd, 10100, 0));
    static char text[9000];
    for (word i = 0; i < sizeof text; i++) text[i] = 'x';
    number("written", call5(CALL_PWRITE, (word)fd, (word)text, sizeof text, 0, 0));
    allocation("punched", fd, allocate(fd, 3, 100, 8192));
    number("read", call3(SYS_lseek, (word)fd, 0, 0) == 0 && call3(CALL_READ, (word)fd, (word)text, sizeof text) == (sword)sizeof text);
    sword kept = 0;
    for (word i = 0; i < sizeof text; i++) kept += text[i] == 'x';
    number("left", kept);
    allocation("punched beyond", fd, allocate(fd, 3, 8192, 1 << 20));
    number("negative", allocate(fd, 0, -1, 1));
    number("empty", allocate(fd, 0, 0, 0));
    number("overflow", allocate(fd, 0, 1LL << 62, 1LL << 62));
    number("no room", allocate(fd, 0, 0, 1LL << 60));
    static const word modes[] = {2, 4, 8, 16, 32, 64, 128, 0x12};
    for (word i = 0; i < sizeof modes / sizeof *modes; i++) number("mode", allocate(fd, modes[i], 0, 4096));
    number("closed", allocate(99, 0, 0, 1));
    sword reading = call4(CALL_OPENAT, (word)-100, (word)name, 0, 0);
    number("read only", allocate(reading, 0, 0, 1));
    sword null = call4(CALL_OPENAT, (word)-100, (word) "/dev/null", 1, 0);
    number("device", allocate(null, 0, 0, 1));
    int ends[2];
    call3(CALL_PIPE, (word)ends, 0, 0);
    number("pipe", allocate(ends[1], 0, 0, 1));
    number("pipe end", allocate(ends[0], 0, 0, 1));
    number("removed", call3(SYS_unlinkat, (word)-100, (word)name, 0));
    put("\n", 1);
}

// futex の、眠らない使い方。
static void futexes(void) {
    static unsigned int room[2] = {5, 0};
    word at = (word)room;
    number("wake", call4(CALL_FUTEX, at, 129, 100, 0));
    number("wake shared", call4(CALL_FUTEX, at, 1, 100, 0));
    number("wake none", call4(CALL_FUTEX, 0, 129, 1, 0));
    number("wake unmapped", call4(CALL_FUTEX, 0, 1, 1, 0));
    number("wake misaligned", call4(CALL_FUTEX, at + 1, 129, 1, 0));
    number("wake realtime", call4(CALL_FUTEX, at, 257, 1, 0));
    number("wake no bits", six(CALL_FUTEX, at, 138, 1, 0, 0, 0));
    number("different", call4(CALL_FUTEX, at, 128, 6, 0));
    number("unmapped", call4(CALL_FUTEX, 0, 128, 0, 0));
    number("bad timeout", call4(CALL_FUTEX, at, 128, 6, 16));
    static sword timeout[2] = {0, 1000000000};
    number("long timeout", call4(CALL_FUTEX, at, 128, 6, (word)timeout));
    number("unknown", call4(CALL_FUTEX, at, 14, 0, 0));
    put("\n", 1);
}

// カーネルの記録は、制限のある機械でだけ比べる。
static void restricted_log(void) {
    static char line[8];
    sword fd = call4(CALL_OPENAT, (word)-100, (word) "/proc/sys/kernel/dmesg_restrict", 0, 0);
    if (call3(CALL_READ, (word)fd, (word)line, sizeof line) < 1 || line[0] != '1') return;
    static char text[64];
    number("read all", call3(CALL_SYSLOG, 3, (word)text, sizeof text));
    number("size", call3(CALL_SYSLOG, 10, 0, 0));
    number("unknown", call3(CALL_SYSLOG, 99, 0, 0));
    put("\n", 1);
}

static void processes(void) {
    sword own = call3(CALL_GETPID, 0, 0, 0);
    sword pid = fork_process();
    if (pid == 0) {
        pause_for(100);
        leave(0);
    }
    listed(own, pid);
    char path[32];
    proc_path(path, pid, "");
    described(path, 0);
    described("/proc/self", 0x100);
    described("/proc/self/cmdline", 0);
    reap(pid);
    listed(own, pid);
}

// 名前の指す所だけを開いた記述子 (`O_PATH`)。
#ifdef __aarch64__
enum { CALL_FCHDIR = 50, CALL_FCHOWNAT = 54 };
#elif defined(__x86_64__)
enum { CALL_FCHDIR = 81, CALL_FCHOWNAT = 260 };
#else
enum { CALL_FCHDIR = 133, CALL_FCHOWNAT = 298 };
#endif

static sword opened_as(const char *name, sword flags) { return call4(CALL_OPENAT, (word)-100, (word)name, (word)flags, 0); }

static void path_refusals(sword fd) {
    static char room[512];
    number("read", call3(CALL_READ, (word)fd, (word)room, 1));
    number("write", call3(CALL_WRITE, (word)fd, (word)room, 1));
    number("seek", call3(CALL_LSEEK, (word)fd, 0, 1));
    number("sync", call3(CALL_FSYNC, (word)fd, 0, 0));
    number("mode", call3(CALL_FCHMOD, (word)fd, 0600, 0));
    number("owner", call3(CALL_FCHOWN, (word)fd, (word)-1, (word)-1));
    number("terminal", call3(CALL_IOCTL, (word)fd, 0x5413, (word)room));
    number("close on exec by request", call3(CALL_IOCTL, (word)fd, 0x5451, 0));
    number("attribute", call4(CALL_FGETXATTR, (word)fd, (word) "user.a", (word)room, sizeof room));
    number("attributes", call3(CALL_FLISTXATTR, (word)fd, (word)room, sizeof room));
    number("entries", call3(CALL_GETDENTS, (word)fd, (word)room, sizeof room));
    number("map", six(CALL_MMAP, 0, 4096, 1, 2, (word)fd, 0));
    number("status change", call3(CALL_FCNTL, (word)fd, 4, 0));
    number("pipe size", call3(CALL_FCNTL, (word)fd, 1032, 0));
}

static void path_opens(void) {
    static const char *file = "path-file", *link = "path-link", *directory = "path-directory";
    static char room[512];
    number("made", opened_as(file, 0101) >= 0);
    number("linked", call3(CALL_SYMLINKAT, (word)file, (word)-100, (word)link));
    number("directory", call3(CALL_MKDIRAT, (word)-100, (word)directory, 0700));
    number("unreadable", call4(CALL_FCHMODAT, (word)-100, (word)file, 0, 0));
    sword fd = opened_as(file, PATH_ONLY | 1 | 01000 | 0100 | 02000);
    number("open", fd >= 0);
    number("flags", call3(CALL_FCNTL, (word)fd, 3, 0));
    number("closes", call3(CALL_FCNTL, (word)fd, 1, 0));
    number("kind", mode_of(fd));
    path_refusals(fd);
    sword copy = call3(CALL_FCNTL, (word)fd, 0, 0);
    number("copied", copy >= 0);
    number("group by name", call5(CALL_FCHOWNAT, (word)fd, (word) "", (word)-1, (word)-1, 0x1000));
    number("closed", call3(CALL_CLOSE, (word)copy, 0, 0));
    number("closed first", call3(CALL_CLOSE, (word)fd, 0, 0));
    number("directory of file", opened_as(file, PATH_ONLY | PATH_DIRECTORY));
    number("missing", opened_as("path-none", PATH_ONLY | 0100));
    sword held = opened_as(link, PATH_ONLY | PATH_NOFOLLOW);
    number("link", held >= 0);
    number("link kind", mode_of(held));
    number("link flags", call3(CALL_FCNTL, (word)held, 3, 0));
    replied("link target", call4(CALL_READLINKAT, (word)held, (word) "", (word)room, sizeof room), room);
    number("link as directory", opened_as(link, PATH_ONLY | PATH_NOFOLLOW | PATH_DIRECTORY));
    number("closed link", call3(CALL_CLOSE, (word)held, 0, 0));
    sword folder = opened_as(directory, PATH_ONLY | PATH_DIRECTORY);
    number("folder", folder >= 0);
    number("folder flags", call3(CALL_FCNTL, (word)folder, 3, 0));
    number("below", call4(CALL_OPENAT, (word)folder, (word) "inside", 0101, 0600) >= 0);
    number("no target", call4(CALL_READLINKAT, (word)folder, (word) "", (word)room, sizeof room));
    number("enter", call3(CALL_FCHDIR, (word)folder, 0, 0));
    number("inside", opened_as("inside", 0) >= 0);
    number("leave", call3(CALL_CHDIR, (word) "..", 0, 0));
    number("unlink inside", call3(CALL_UNLINKAT, (word)folder, (word) "inside", 0));
    number("unlink link", call3(CALL_UNLINKAT, (word)-100, (word)link, 0));
    number("unlink file", call3(CALL_UNLINKAT, (word)-100, (word)file, 0));
    number("unlink directory", call3(CALL_UNLINKAT, (word)-100, (word)directory, 0x200));
}


#include "namespaces.h"
#include "userns.h"
#include "uts.h"
#include "ipcns.h"
#include "chroot.h"

#include "pidfd.h"
#include "setns.h"
#include "cpulimit.h"
#include "processcount.h"
#include "timerfd.h"
#include "signalfd.h"
#include "sigwait.h"
#include "proclimits.h"
#include "random.h"
#include "procvalues.h"
#include "timens.h"
#include "cgroupns.h"
#include "pidns.h"
#include "reuseport.h"
#include "vmaname.h"
#include "mounts.h"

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
    else if (same(scene, "borrowed")) borrowed(words + count + 1);
    else if (same(scene, "held")) held();
    else if (same(scene, "piped")) piped();
    else if (same(scene, "broken")) broken();
    else if (same(scene, "sleepers")) sleepers();
    else if (same(scene, "timed")) timed();
    else if (same(scene, "fed")) fed();
    else if (same(scene, "devices")) devices();
    else if (same(scene, "arguments")) arguments(count, words);
    else if (same(scene, "processes")) processes();
    else if (same(scene, "stats")) stats();
    else if (same(scene, "volumes")) volumes();
    else if (same(scene, "machine")) machine();
    else if (same(scene, "reports")) reports();
    else if (same(scene, "priorities")) priorities();
    else if (same(scene, "schedules")) schedules();
    else if (same(scene, "message_queues")) message_queues();
    else if (same(scene, "semaphores")) semaphores();
    else if (same(scene, "inotify")) inotify();
    else if (same(scene, "listings")) listings();
    else if (same(scene, "rights")) rights();
    else if (same(scene, "namespaces")) namespaces();
    else if (same(scene, "userns")) userns();
    else if (same(scene, "peer_credentials")) peer_credentials();
    else if (same(scene, "uts")) uts();
    else if (same(scene, "ipcns")) ipcns();
    else if (same(scene, "chroot")) chroot_scene();
    else if (same(scene, "setns")) setns_scene();
    else if (same(scene, "timens")) timens_scene(words);
    else if (same(scene, "timens_executed")) timens_executed();
    else if (same(scene, "timens_ring")) timens_ring_scene();
    else if (same(scene, "cgroupns")) cgroupns_scene();
    else if (same(scene, "pidns")) pidns_scene();
    else if (same(scene, "mounts")) mounts_scene();
    else if (same(scene, "shared_volume")) shared_volume();
    else if (same(scene, "file_locks")) file_locks();
    else if (same(scene, "record_locks")) record_locks();
    else if (same(scene, "timed_polls")) timed_polls();
    else if (same(scene, "resource_limits")) resource_limits();
    else if (same(scene, "stack_limit")) stack_limit();
    else if (same(scene, "tcp_options")) tcp_options();
    else if (same(scene, "pidfds")) pidfds();
    else if (same(scene, "file_size_limit")) file_size_limit();
    else if (same(scene, "memory_limit")) memory_limit();
    else if (same(scene, "unnamed_files")) unnamed_files();
    else if (same(scene, "shared_files")) shared_files();
    else if (same(scene, "cpu_limits")) cpu_limits();
    else if (same(scene, "descriptor_timers")) descriptor_timers();
    else if (same(scene, "signal_descriptors")) signal_descriptors();
    else if (same(scene, "signal_waits")) signal_waits();
    else if (same(scene, "process_limits")) process_limits();
    else if (same(scene, "random_settings")) random_settings();
    else if (same(scene, "process_values")) process_values();
    else if (same(scene, "process_counts")) process_counts();
    else if (same(scene, "process_counts_as_root")) process_counts_as_root();
    else if (same(scene, "placed")) placed();
    else if (same(scene, "quiet")) text("ran\n");
    else if (same(scene, "inotify_child")) inotify_child();
    else if (same(scene, "segments")) segments();
    else if (same(scene, "clock_adjustments")) clock_adjustments();
    else if (same(scene, "io_priorities")) io_priorities();
    else if (same(scene, "personas")) personas();
    else if (same(scene, "attributes")) attributes();
    else if (same(scene, "advices")) advices();
    else if (same(scene, "memories")) memories();
    else if (same(scene, "events")) event_polls();
    else if (same(scene, "socket_events")) socket_events();
    else if (same(scene, "inet_events")) inet_events();
    else if (same(scene, "watched_input")) watched_input();
    else if (same(scene, "maps")) mapped_files();
    else if (same(scene, "paths")) path_opens();
    else if (same(scene, "mount_table")) mount_table();
    else if (same(scene, "clones")) clones();
    else if (same(scene, "waits")) waits();
    else if (same(scene, "absent")) absent();
    else if (same(scene, "statistics")) { statistics(); fixed_files(); settings(); }
    else if (same(scene, "flushes")) flushes();
    else if (same(scene, "locks")) { futexes(); restricted_log(); }
    else if (same(scene, "allocations")) allocations();
    else if (same(scene, "owners")) owners();
    else if (same(scene, "fifos")) fifos();
    else if (same(scene, "stops")) stops();
    else if (same(scene, "places")) places();
    else if (same(scene, "titles")) titles();
    else if (same(scene, "descriptors")) descriptors();
    else if (same(scene, "devlinks")) device_links();
    else if (same(scene, "reports_on")) reports_on_processes();
    else if (same(scene, "sockets")) sockets();
    else if (same(scene, "pairs")) pairs();
    else if (same(scene, "nodes")) nodes();
    else if (same(scene, "inet6")) inet6();
    else if (same(scene, "terminals")) terminals();
    else if (same(scene, "terminal_jobs")) terminal_jobs();
    else if (same(scene, "naming")) naming();
    else if (same(scene, "listening")) listening();
    else if (same(scene, "messages")) messages();
    else if (same(scene, "datagrams")) datagrams();
    else if (same(scene, "envelopes")) envelopes();
    else if (same(scene, "internet")) internet();
    else if (same(scene, "internet_talk")) internet_talk();
    else if (same(scene, "internet_waiting")) internet_waiting();
    else if (same(scene, "internet_reuse")) internet_reuse();
    else if (same(scene, "internet_balance")) internet_balance();
    else if (same(scene, "memory_names")) memory_names();
    else if (same(scene, "fork_advices")) fork_advices();
    else if (same(scene, "protection_keys")) protection_keys();
    else if (same(scene, "internet_udp")) internet_udp();
    else if (same(scene, "internet_table")) internet_table();
    else if (same(scene, "internet_names")) internet_names();
    else if (same(scene, "privileged")) privileged();
    else if (same(scene, "pivot_order")) pivot_order();
    else if (same(scene, "device_commands")) device_commands();
    else if (same(scene, "outbound")) outbound();
    else if (same(scene, "queues")) queues();
    else if (same(scene, "hosted")) hosted();
    else if (same(scene, "networks")) networks();
    else if (same(scene, "system_files")) system_files();
    else if (same(scene, "route_tables")) route_tables();
    else if (same(scene, "interface_requests")) interface_requests();
    else if (same(scene, "rings")) rings();
    else if (same(scene, "ring_moves")) ring_moves();
    else if (same(scene, "ring_blocks")) ring_blocks();
    else if (same(scene, "ring_times")) ring_times();
    else if (same(scene, "ring_polls")) ring_polls();
    else if (same(scene, "ring_sockets")) ring_sockets();
    else if (same(scene, "ring_events")) ring_events();
    else if (same(scene, "ring_files")) ring_registered_files();
    else if (same(scene, "ring_buffers")) ring_registered_buffers();
    else if (same(scene, "ring_links")) ring_links();
    else if (same(scene, "ring_waitall")) ring_wait_all();
    else if (same(scene, "ring_guards")) ring_guards();
    else if (same(scene, "ring_openings")) ring_openings();
    else if (same(scene, "ring_epoll_control")) ring_epoll_control();
    else if (same(scene, "ring_name_changes")) ring_name_changes();
    else if (same(scene, "ring_descriptor_waits")) ring_descriptor_waits();
    else if (same(scene, "ring_quiet_repeats")) ring_quiet_repeats();
    else if (same(scene, "ring_drains")) ring_drains();
    else if (same(scene, "ring_direct")) ring_direct();
    else if (same(scene, "ring_multi")) ring_multishots();
    else if (same(scene, "ring_watch")) ring_watches();
    else if (same(scene, "ring_provided")) ring_provided();
    else if (same(scene, "ring_orphans")) ring_orphans();
    else if (same(scene, "ring_chain_orphans")) ring_chain_orphans();
#ifdef __i386__
    else if (same(scene, "old")) old();
#endif
#ifndef __aarch64__
    else if (same(scene, "vfork")) virtual_fork();
    else if (same(scene, "left_behind")) left_behind();
#endif
    else return 2;
    return 0;
}
