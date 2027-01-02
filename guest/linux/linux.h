// Linux のシステムコールを直に呼ぶ、C のランタイムの無いゲストの土台 (i386・x86-64・Arm64)。
#ifndef SAKE_GUEST_LINUX_H
#define SAKE_GUEST_LINUX_H

typedef unsigned int u32;
typedef unsigned char u8;
typedef unsigned long long u64;
// 番地・長さ・システムコールの引数と答えの幅。
typedef unsigned long word;
typedef long sword;

#ifdef __aarch64__

enum {
    SYS_dup3 = 24, SYS_fcntl = 25, SYS_mkdirat = 34, SYS_unlinkat = 35, SYS_chdir = 49, SYS_fchdir = 50, SYS_openat = 56, SYS_close = 57, SYS_nanosleep = 101, SYS_umask = 166,
    SYS_close_range = 436, SYS_ioctl = 29, SYS_read = 63, SYS_write = 64, SYS_readv = 65, SYS_writev = 66, SYS_sendfile64 = 71, SYS_ppoll = 73, SYS_lseek = 62, SYS_pread64 = 67, SYS_pwrite64 = 68, SYS_readlinkat = 78,
    SYS_execve = 221, SYS_execveat = 281,
    SYS_exit = 93, SYS_exit_group = 94, SYS_set_tid_address = 96, SYS_set_robust_list = 99, SYS_clock_gettime = 113, SYS_clock_getres = 114,
    SYS_sigaltstack = 132, SYS_rt_sigaction = 134, SYS_rt_sigprocmask = 135, SYS_setgid32 = 144, SYS_setuid32 = 146, SYS_getresuid32 = 148, SYS_getresgid32 = 150,
    SYS_uname = 160, SYS_ugetrlimit = 163, SYS_prctl = 167, SYS_gettimeofday = 169, SYS_getpid = 172, SYS_getppid = 173,
    SYS_getuid32 = 174, SYS_geteuid32 = 175, SYS_getgid32 = 176, SYS_getegid32 = 177, SYS_gettid = 178, SYS_brk = 214,
    SYS_munmap = 215, SYS_mmap = 222, SYS_mprotect = 226, SYS_prlimit64 = 261, SYS_getrandom = 278, SYS_rseq = 293, SYS_clone = 220, SYS_wait4 = 260, SYS_setfsuid32 = 151, SYS_setfsgid32 = 152, SYS_capget = 90, SYS_capset = 91,
};

static inline sword call6(word n, word a, word b, word c, word d, word e, word f) {
    register word x8 __asm__("x8") = n;
    register word x0 __asm__("x0") = a;
    register word x1 __asm__("x1") = b;
    register word x2 __asm__("x2") = c;
    register word x3 __asm__("x3") = d;
    register word x4 __asm__("x4") = e;
    register word x5 __asm__("x5") = f;
    __asm__ volatile("svc #0" : "+r"(x0) : "r"(x8), "r"(x1), "r"(x2), "r"(x3), "r"(x4), "r"(x5) : "memory", "cc");
    return (sword)x0;
}

static inline sword call3(word n, word a, word b, word c) { return call6(n, a, b, c, 0, 0, 0); }
static inline sword call4(word n, word a, word b, word c, word d) { return call6(n, a, b, c, d, 0, 0); }
static inline sword call5(word n, word a, word b, word c, word d, word e) { return call6(n, a, b, c, d, e, 0); }

#elif defined(__x86_64__)

enum {
    SYS_exit = 60, SYS_read = 0, SYS_write = 1, SYS_open = 2, SYS_close = 3, SYS_chdir = 80, SYS_getpid = 39, SYS_getuid = 102, SYS_brk = 12,
    SYS_getgid = 104, SYS_geteuid = 107, SYS_getegid = 108, SYS_getppid = 110, SYS_munmap = 11, SYS_uname = 63, SYS_mprotect = 10, SYS_readv = 19,
    SYS_writev = 20, SYS_getuid32 = 102, SYS_getgid32 = 104, SYS_geteuid32 = 107, SYS_getresuid32 = 118, SYS_getresgid32 = 120, SYS_getegid32 = 108,
    SYS_gettid = 186, SYS_set_thread_area = 205, SYS_get_thread_area = 211, SYS_exit_group = 231, SYS_ioctl = 16, SYS_poll = 7, SYS_rt_sigaction = 13,
    SYS_rt_sigprocmask = 14, SYS_sigaltstack = 131, SYS_mkdir = 83, SYS_umask = 95, SYS_dup2 = 33, SYS_fchdir = 81, SYS_nanosleep = 35, SYS_time = 201,
    SYS_setuid = 105, SYS_setgid = 106, SYS_getrlimit = 97, SYS_gettimeofday = 96, SYS_prctl = 157, SYS_sendfile = 40, SYS_ugetrlimit = 97,
    SYS_setuid32 = 105, SYS_setgid32 = 106, SYS_sendfile64 = 40, SYS_clock_gettime = 228, SYS_clock_getres = 229, SYS_prlimit64 = 302, SYS_clone = 56, SYS_wait4 = 61, SYS_setfsuid32 = 122, SYS_setfsgid32 = 123, SYS_capget = 125, SYS_capset = 126,
    SYS_getrandom = 318, SYS_rseq = 334, SYS_execve = 59, SYS_fcntl = 72, SYS_readlink = 89, SYS_lseek = 8, SYS_pread64 = 17, SYS_pwrite64 = 18,
    SYS_openat = 257, SYS_unlinkat = 263, SYS_execveat = 322, SYS_close_range = 436, SYS_set_tid_address = 218, SYS_set_robust_list = 273,
    SYS_mmap = 9, SYS_arch_prctl = 158, SYS_fstat = 5, SYS_newfstatat = 262,
};

static inline sword call6(word n, word a, word b, word c, word d, word e, word f) {
    register word r10 __asm__("r10") = d;
    register word r8 __asm__("r8") = e;
    register word r9 __asm__("r9") = f;
    sword result;
    __asm__ volatile("syscall" : "=a"(result) : "0"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9) : "memory", "rcx", "r11", "cc");
    return result;
}

static inline sword call3(word n, word a, word b, word c) { return call6(n, a, b, c, 0, 0, 0); }
static inline sword call4(word n, word a, word b, word c, word d) { return call6(n, a, b, c, d, 0, 0); }
static inline sword call5(word n, word a, word b, word c, word d, word e) { return call6(n, a, b, c, d, e, 0); }

#else

enum {
    SYS_exit = 1, SYS_read = 3, SYS_write = 4, SYS_open = 5, SYS_close = 6, SYS_chdir = 12, SYS_getpid = 20, SYS_getuid = 24, SYS_brk = 45, SYS_getgid = 47,
    SYS_geteuid = 49, SYS_getegid = 50, SYS_getppid = 64, SYS_munmap = 91, SYS_uname = 122, SYS_mprotect = 125,
    SYS_readv = 145, SYS_writev = 146, SYS_mmap2 = 192, SYS_getuid32 = 199, SYS_getgid32 = 200, SYS_geteuid32 = 201, SYS_getresuid32 = 209, SYS_getresgid32 = 211,
    SYS_getegid32 = 202, SYS_gettid = 224,
    SYS_set_thread_area = 243, SYS_get_thread_area = 244, SYS_exit_group = 252, SYS_ioctl = 54,
    SYS_poll = 168, SYS_rt_sigaction = 174, SYS_rt_sigprocmask = 175, SYS_sigaltstack = 186,
    SYS_mkdir = 39, SYS_umask = 60, SYS_dup2 = 63, SYS_fchdir = 133, SYS_nanosleep = 162,
    SYS_time = 13, SYS_setuid = 23, SYS_setgid = 46, SYS_getrlimit = 76, SYS_gettimeofday = 78, SYS_prctl = 172,
    SYS_sendfile = 187, SYS_ugetrlimit = 191, SYS_setuid32 = 213, SYS_setgid32 = 214, SYS_sendfile64 = 239, SYS_clone = 120, SYS_wait4 = 114, SYS_setfsuid32 = 215, SYS_setfsgid32 = 216, SYS_capget = 184, SYS_capset = 185,
    SYS_clock_gettime = 265, SYS_clock_getres = 266, SYS_clock_getres_time64 = 406, SYS_prlimit64 = 340, SYS_getrandom = 355, SYS_rseq = 386, SYS_clock_gettime64 = 403,
    SYS_execve = 11, SYS_fcntl = 55, SYS_readlink = 85, SYS_lseek = 19, SYS_pread64 = 180, SYS_pwrite64 = 181, SYS_openat = 295, SYS_unlinkat = 301, SYS_execveat = 358,
    SYS_close_range = 436, SYS_set_tid_address = 258, SYS_set_robust_list = 311,
};

static inline sword call3(word n, word a, word b, word c) {
    sword result;
    __asm__ volatile("int $0x80" : "=a"(result) : "0"(n), "b"(a), "c"(b), "d"(c) : "memory");
    return result;
}

static inline sword call4(word n, word a, word b, word c, word d) {
    sword result;
    __asm__ volatile("int $0x80" : "=a"(result) : "0"(n), "b"(a), "c"(b), "d"(c), "S"(d) : "memory");
    return result;
}

static inline sword call5(word n, word a, word b, word c, word d, word e) {
    sword result;
    __asm__ volatile("int $0x80" : "=a"(result) : "0"(n), "b"(a), "c"(b), "d"(c), "S"(d), "D"(e) : "memory");
    return result;
}

#endif

__attribute__((noreturn)) static inline void leave(int code) {
    for (;;) call3(SYS_exit_group, (word)code, 0, 0);
}

static inline word length(const char *text) {
    word n = 0;
    while (text[n]) n++;
    return n;
}

static inline int same(const char *a, const char *b) {
    while (*a && *a == *b) a++, b++;
    return *a == *b;
}

// 全部書く。書けなければ終わる。
static inline void put(const void *data, word len) {
    const char *at = data;
    while (len) {
        sword wrote = call3(SYS_write, 1, (word)at, len);
        if (wrote <= 0) leave(111);
        at += wrote;
        len -= (word)wrote;
    }
}

static inline void text(const char *s) { put(s, length(s)); }

// 値を、番地の幅の桁の数で書く。
static inline void hex(const char *name, word value) {
    enum { DIGITS = sizeof(word) * 2 };
    char digits[DIGITS + 1];
    for (int i = DIGITS - 1; i >= 0; i--, value >>= 4) digits[i] = "0123456789abcdef"[value & 15];
    digits[DIGITS] = '\n';
    text(name);
    text(" ");
    put(digits, sizeof digits);
}

// カーネルが置いた vDSO と、その下のデータのページを外す。後の割り当ての番地が、vDSO の有無や大きさによらず同じになる。
// 静的な実行ファイルの、番地を固定した実行で使う。Arm64 は置かれる所が決まっている (sake は AT_SYSINFO_EHDR を渡さない)。
// 他は AT_SYSINFO_EHDR のあるときだけ外す (sake は i386 と x86-64 に vDSO を置かない)。
static inline void drop_vdso(word *stack) {
#ifdef __aarch64__
    const word top = 0xfffff8000000;
#elif defined(__x86_64__)
    const word top = 0x7ffff7fff000;
#else
    const word top = 0xf7ffe000;
#endif
#if defined(__i386__) || defined(__x86_64__)
    word *at = stack + 1 + stack[0] + 1;
    while (*at) at++;
    for (at++; at[0]; at += 2) {
        if (at[0] != 33) continue;
        word from = at[1] - 0x10000;
        if (call3(SYS_munmap, from, top - from, 0)) leave(112);
    }
#else
    (void)stack;
    if (call3(SYS_munmap, top - 0x10000, 0x10000, 0)) leave(112);
#endif
}

// 0 のページを置く (mmap2 か mmap。位置は 0)。
static inline word map(word at, word len, word prot, word flags, word file) {
#ifndef __i386__
    return (word)call6(SYS_mmap, at, len, prot, flags, file, 0);
#else
    // mmap2 の 6 番目の引数 (位置) は ebp で渡すので、0 にして呼ぶ。
    word result;
    __asm__ volatile("push %%ebp\n xor %%ebp, %%ebp\n int $0x80\n pop %%ebp" : "=a"(result) : "0"((word)SYS_mmap2), "b"(at), "c"(len), "d"(prot), "S"(flags), "D"(file) : "memory");
    return result;
#endif
}

// 最初のスタックポインタを渡して start を呼ぶ。
int start(word *stack);
#ifdef __aarch64__
__asm__(".globl _start\n_start:\n mov x29, xzr\n mov x30, xzr\n mov x0, sp\n b begin\n");
#elif defined(__x86_64__)
__asm__(".globl _start\n_start:\n xor %ebp, %ebp\n mov %rsp, %rdi\n and $-16, %rsp\n call begin\n hlt\n");
#else
__asm__(".globl _start\n_start:\n xor %ebp, %ebp\n mov %esp, %eax\n and $-16, %esp\n sub $12, %esp\n push %eax\n call begin\n hlt\n");
#endif
__attribute__((used, noreturn)) void begin(word *stack) { leave(start(stack)); }

#endif
