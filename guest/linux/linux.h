// i386 の Linux のシステムコールを直に呼ぶ、C のランタイムの無いゲストの土台。
#ifndef SAKE_GUEST_LINUX_H
#define SAKE_GUEST_LINUX_H

typedef unsigned int u32;
typedef unsigned char u8;

enum {
    SYS_exit = 1, SYS_read = 3, SYS_write = 4, SYS_open = 5, SYS_close = 6, SYS_chdir = 12, SYS_getpid = 20, SYS_getuid = 24, SYS_brk = 45, SYS_getgid = 47,
    SYS_geteuid = 49, SYS_getegid = 50, SYS_getppid = 64, SYS_munmap = 91, SYS_uname = 122, SYS_mprotect = 125,
    SYS_readv = 145, SYS_writev = 146, SYS_mmap2 = 192, SYS_getuid32 = 199, SYS_getgid32 = 200, SYS_geteuid32 = 201,
    SYS_getegid32 = 202, SYS_gettid = 224,
    SYS_set_thread_area = 243, SYS_get_thread_area = 244, SYS_exit_group = 252, SYS_ioctl = 54,
    SYS_poll = 168, SYS_rt_sigaction = 174, SYS_rt_sigprocmask = 175, SYS_sigaltstack = 186,
    SYS_mkdir = 39, SYS_umask = 60, SYS_dup2 = 63, SYS_fchdir = 133,
    SYS_time = 13, SYS_setuid = 23, SYS_setgid = 46, SYS_getrlimit = 76, SYS_gettimeofday = 78, SYS_prctl = 172,
    SYS_sendfile = 187, SYS_ugetrlimit = 191, SYS_setuid32 = 213, SYS_setgid32 = 214, SYS_sendfile64 = 239,
    SYS_clock_gettime = 265, SYS_prlimit64 = 340, SYS_getrandom = 355, SYS_rseq = 386, SYS_clock_gettime64 = 403,
    SYS_close_range = 436, SYS_set_tid_address = 258, SYS_set_robust_list = 311,
};

static inline int call3(u32 n, u32 a, u32 b, u32 c) {
    int result;
    __asm__ volatile("int $0x80" : "=a"(result) : "0"(n), "b"(a), "c"(b), "d"(c) : "memory");
    return result;
}

static inline int call4(u32 n, u32 a, u32 b, u32 c, u32 d) {
    int result;
    __asm__ volatile("int $0x80" : "=a"(result) : "0"(n), "b"(a), "c"(b), "d"(c), "S"(d) : "memory");
    return result;
}

static inline int call5(u32 n, u32 a, u32 b, u32 c, u32 d, u32 e) {
    int result;
    __asm__ volatile("int $0x80" : "=a"(result) : "0"(n), "b"(a), "c"(b), "d"(c), "S"(d), "D"(e) : "memory");
    return result;
}

__attribute__((noreturn)) static inline void leave(int code) {
    for (;;) call3(SYS_exit_group, (u32)code, 0, 0);
}

static inline u32 length(const char *text) {
    u32 n = 0;
    while (text[n]) n++;
    return n;
}

static inline int same(const char *a, const char *b) {
    while (*a && *a == *b) a++, b++;
    return *a == *b;
}

// 全部書く。書けなければ終わる。
static inline void put(const void *data, u32 len) {
    const char *at = data;
    while (len) {
        int wrote = call3(SYS_write, 1, (u32)at, len);
        if (wrote <= 0) leave(111);
        at += wrote;
        len -= (u32)wrote;
    }
}

static inline void text(const char *s) { put(s, length(s)); }

static inline void hex(const char *name, u32 value) {
    char digits[9];
    for (int i = 7; i >= 0; i--, value >>= 4) digits[i] = "0123456789abcdef"[value & 15];
    digits[8] = '\n';
    text(name);
    text(" ");
    put(digits, 9);
}

// カーネルが置いた vDSO と、その下のデータのページを外す (AT_SYSINFO_EHDR があるときだけ。sake は vDSO を置かない)。
// 後の割り当ての番地が、vDSO の有無によらず同じになる。
static inline void drop_vdso(u32 *stack) {
    u32 *at = stack + 1 + stack[0] + 1;
    while (*at) at++;
    for (at++; at[0]; at += 2) {
        if (at[0] != 33) continue;
        u32 from = at[1] - 0x10000;
        if (call3(SYS_munmap, from, 0xf7ffe000 - from, 0)) leave(112);
    }
}

// 最初の ESP を渡して main を呼ぶ。
int start(u32 *stack);
__asm__(".globl _start\n_start:\n xor %ebp, %ebp\n mov %esp, %eax\n and $-16, %esp\n sub $12, %esp\n push %eax\n call begin\n hlt\n");
__attribute__((used, noreturn)) void begin(u32 *stack) { leave(start(stack)); }

#endif
