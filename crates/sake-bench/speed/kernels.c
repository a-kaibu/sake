/* 同じ処理を本物と sake で走らせて、1 回の時間を比べる (README.md)。引数は項目の名前 (無ければ全部)。
 * 出力は「名前 1回のナノ秒の中央値 最小 最大」。 */
#ifdef _WIN32
/* CRT のヘッダーと起動の処理を使わず、msvcrt.dll を直に呼ぶ (README.md の作り方)。 */
#include <stdint.h>
#include <stddef.h>
#define IMPORT __declspec(dllimport)
IMPORT unsigned __stdcall GetCurrentProcessId(void); IMPORT int __stdcall QueryPerformanceCounter(long long *); IMPORT int __stdcall QueryPerformanceFrequency(long long *);
IMPORT int printf(const char *, ...); IMPORT int _snprintf(char *, size_t, const char *, ...); IMPORT int fflush(void *);
IMPORT void exit(int); IMPORT void qsort(void *, size_t, size_t, int (*)(const void *, const void *)); IMPORT void *malloc(size_t); IMPORT void free(void *);
IMPORT void *memset(void *, int, size_t); IMPORT void *memcpy(void *, const void *, size_t); IMPORT size_t strlen(const char *);
IMPORT char *strstr(const char *, const char *); IMPORT char *strchr(const char *, int); IMPORT int strcmp(const char *, const char *);
IMPORT void *__stdcall CreateFileA(const char *, unsigned long, unsigned long, void *, unsigned long, unsigned long, void *);
IMPORT int __stdcall ReadFile(void *, void *, unsigned long, unsigned long *, void *); IMPORT int __stdcall WriteFile(void *, const void *, unsigned long, unsigned long *, void *);
IMPORT unsigned long __stdcall SetFilePointer(void *, long, long *, unsigned long); IMPORT int __stdcall CloseHandle(void *); IMPORT int __stdcall DeleteFileA(const char *);
IMPORT int __getmainargs(int *, char ***, char ***, int, int *);
#define snprintf _snprintf
#define unlink DeleteFileA
#define SYS_getpid 0
#define syscall(number) GetCurrentProcessId()
#define stdout NULL
#define perror(what) ((void)(what))
int _fltused = 0;
void __main(void) {}
#else
#define _GNU_SOURCE
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#include <unistd.h>
#include <fcntl.h>
#include <sys/syscall.h>
#include <time.h>

#endif

static uint32_t rng = 12345;
static uint32_t next(void) { rng ^= rng << 13; rng ^= rng >> 17; rng ^= rng << 5; return rng; }
static int cmp(const void *a, const void *b) { uint32_t x = *(const uint32_t *)a, y = *(const uint32_t *)b; return (x > y) - (x < y); }

static uint32_t integer(long n) {
    static unsigned char data[16384]; static uint32_t table[256]; uint32_t sum = 0;
    for (int i = 0; i < 256; i++) { uint32_t c = i; for (int k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >> 1) : c >> 1; table[i] = c; }
    for (int i = 0; i < 16384; i++) data[i] = next();
    while (n--) { uint32_t c = ~0u; for (int i = 0; i < 16384; i++) c = table[(c ^ data[i]) & 255] ^ (c >> 8); sum += c; data[c & 16383]++; }
    return sum;
}
static uint32_t sort(long n) {
    static uint32_t a[4096]; uint32_t sum = 0;
    while (n--) { for (int i = 0; i < 4096; i++) a[i] = next(); qsort(a, 4096, 4, cmp); sum += a[2048]; }
    return sum;
}
__attribute__((noinline)) static uint32_t fib(uint32_t k) { return k < 2 ? k : fib(k - 1) + fib(k - 2); }
static uint32_t calls(long n) { uint32_t sum = 0; volatile uint32_t k = 20; while (n--) sum += fib(k); return sum; }
static uint32_t copy(long n) {
    static char a[65536], b[65536]; uint32_t sum = 0; volatile size_t size = sizeof a;
    while (n--) { memset(a, (int)n, size); memcpy(b, a, size); sum += (unsigned char)b[n & 65535]; }
    return sum;
}
static uint32_t string(long n) {
    static char text[4096]; uint32_t sum = 0;
    for (int i = 0; i < 4095; i++) text[i] = 'a' + next() % 26;
    memcpy(text + 4000, "needle", 6);
    while (n--) { sum += strlen(text + (n & 15)); sum += strstr(text, "needle") - text; sum += strchr(text, '!') == NULL; sum += strcmp(text + 16, text + 16 + (n & 1)) > 0; }
    return sum;
}
static uint32_t format(long n) {
    char out[256]; uint32_t sum = 0;
    while (n--) { sum += snprintf(out, sizeof out, "%d %08x %s %.6f", (int)n, (unsigned)n * 2654435761u, "sake", (double)n / 7.0); sum += (unsigned char)out[3]; }
    return sum;
}
static uint32_t floating(long n) {
    static double a[64][64], b[64][64], c[64][64]; double sum = 0;
    for (int i = 0; i < 64; i++) for (int j = 0; j < 64; j++) { a[i][j] = (i + j) * 0.5; b[i][j] = (i - j) * 0.25; }
    while (n--) { for (int i = 0; i < 64; i++) for (int j = 0; j < 64; j++) { double t = 0; for (int k = 0; k < 64; k++) t += a[i][k] * b[k][j]; c[i][j] = t; } sum += c[n & 63][5]; a[0][0] += 1; }
    return (uint32_t)(long long)sum;
}
static uint32_t chase(long n) {
    size_t size = 1 << 21; uint32_t *next_of = malloc(size * 4); uint32_t at = 0;
    for (size_t i = 0; i < size; i++) next_of[i] = i;
    for (size_t i = size - 1; i > 0; i--) { size_t j = next() % i; uint32_t t = next_of[i]; next_of[i] = next_of[j]; next_of[j] = t; }
    n *= 1000; while (n--) at = next_of[at];
    return at;
}
static uint32_t heap(long n) {
    static void *slot[256]; uint32_t sum = 0;
    while (n--) { uint32_t r = next(); int i = r & 255; free(slot[i]); slot[i] = malloc(16 + (r >> 8) % 2000); *(char *)slot[i] = r; sum += *(char *)slot[i]; }
    return sum;
}
static uint32_t systemcall(long n) { uint32_t sum = 0; while (n--) sum += syscall(SYS_getpid) > 0; return sum; }
#ifdef _WIN32
static uint32_t file(long n) {
    static char block[4096]; uint32_t sum = 0;
    while (n--) {
        void *handle = CreateFileA("speed.tmp", 0xC0000000u /* GENERIC_READ | GENERIC_WRITE */, 0, NULL, 2 /* CREATE_ALWAYS */, 0x80, NULL); unsigned long moved;
        if (handle == (void *)-1) { exit(1); }
        for (int i = 0; i < 16; i++) { WriteFile(handle, block, 4096, &moved, NULL); sum += moved; }
        SetFilePointer(handle, 0, NULL, 0);
        for (int i = 0; i < 16; i++) { ReadFile(handle, block, 4096, &moved, NULL); sum += moved; }
        CloseHandle(handle);
    }
    return sum;
}
#else
static uint32_t file(long n) {
    static char block[4096]; uint32_t sum = 0;
    while (n--) { int fd = open("speed.tmp", O_RDWR | O_CREAT | O_TRUNC, 0644); if (fd < 0) { perror("open"); exit(1); } for (int i = 0; i < 16; i++) sum += write(fd, block, 4096); lseek(fd, 0, SEEK_SET); for (int i = 0; i < 16; i++) sum += read(fd, block, 4096); close(fd); }
    return sum;
}
#endif

static const struct { const char *name; uint32_t (*run)(long); } kernels[] = {
    {"integer", integer}, {"sort", sort}, {"calls", calls}, {"copy", copy}, {"string", string}, {"format", format},
    {"float", floating}, {"chase", chase}, {"heap", heap}, {"syscall", systemcall}, {"file", file},
};
#ifdef _WIN32
static double now(void) { long long at, rate; QueryPerformanceCounter(&at); QueryPerformanceFrequency(&rate); return (double)at / rate; }
#else
static double now(void) { struct timespec at; clock_gettime(CLOCK_MONOTONIC, &at); return at.tv_sec + at.tv_nsec * 1e-9; }
#endif
static volatile uint32_t sink;
static double once(uint32_t (*run)(long), long n) { double start = now(); sink += run(n); return now() - start; }
static int order(const void *a, const void *b) { double x = *(const double *)a, y = *(const double *)b; return (x > y) - (x < y); }

int main(int argc, char **argv) {
    for (unsigned i = 0; i < sizeof kernels / sizeof *kernels; i++) {
        if (argc > 1 && strcmp(argv[1], kernels[i].name)) continue;
        /* n が 0 の時間 (表を作るなどの準備) を、後の時間から引く。 */
        double setup = once(kernels[i].run, 0), times[5];
        long n = 1;
        for (;;) {
            double took = once(kernels[i].run, n) - setup;
            if (took >= 0.5 || n >= 1L << 29) break;
            n = took < 0.05 ? n * 4 : (long)(n * (0.7 / took)) + 1;
        }
        for (int a = 0; a < 5; a++) times[a] = (once(kernels[i].run, n) - setup) * 1e9 / n;
        qsort(times, 5, sizeof *times, order);
        printf("%s %.1f %.1f %.1f n=%ld\n", kernels[i].name, times[2], times[0], times[4], n);
        fflush(stdout);
        unlink("speed.tmp");
    }
    return 0;
}

#ifdef _WIN32
void entry(void) {
    int argc, mode = 0; char **argv, **env;
    __getmainargs(&argc, &argv, &env, 0, &mode);
    exit(main(argc, argv));
}
#endif
