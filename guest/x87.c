/*
 * x87 の縦断シナリオ: 起動したスレッドと作ったスレッドの x87 の初めの状態 (制御語・状態語・タグ語)、
 * 既定の精度 (53 ビット) での double の計算、精度と丸めの切り替え、隠した例外のフラグ、整数との
 * 変換、比較の結果を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

/* 浮動小数点数を使うオブジェクトが参照する印 (C のランタイムが置くものを、ここで置く)。 */
int _fltused = 0;

/* FNSTENV の像 (28 バイト)。FIP などの番地は実行のたびに変わるので、語の三つだけを書く。 */
typedef struct {
    DWORD control;
    DWORD status;
    DWORD tags;
    DWORD rest[4];
} Env;

static void state(const char *name) {
    Env env;
    char key[40];
    DWORD n = 0;
    __asm__ volatile("fnstenv %0\n\tfldenv %0" : "=m"(env));
    while (name[n] != 0 && n < 24) {
        key[n] = name[n];
        n++;
    }
    key[n] = 0;
    put(key);
    put(".control=");
    put_hex(env.control & 0xFFFFu);
    put(" status=");
    put_hex(env.status & 0xFFFFu);
    put(" tags=");
    put_hex(env.tags & 0xFFFFu);
    put("\r\n");
}

static void set_control(unsigned short control) {
    __asm__ volatile("fldcw %0" : : "m"(control));
}

static unsigned short status_word(void) {
    unsigned short status;
    __asm__ volatile("fnstsw %0" : "=m"(status));
    return status;
}

static void clear_exceptions(void) {
    __asm__ volatile("fnclex");
}

/* double のビットを上と下の二語で書く。 */
static void bits(const char *name, double value) {
    union {
        double value;
        DWORD words[2];
    } u;
    u.value = value;
    put(name);
    put("=");
    put_hex(u.words[1]);
    put(":");
    put_hex(u.words[0]);
    put("\r\n");
}

/* 80 ビットの値を、いまの精度のまま書く (上の 2 バイト、仮数の上と下)。 */
static void extended(const char *name, const unsigned char *image) {
    DWORD low = (DWORD)image[0] | (DWORD)image[1] << 8 | (DWORD)image[2] << 16 | (DWORD)image[3] << 24;
    DWORD high = (DWORD)image[4] | (DWORD)image[5] << 8 | (DWORD)image[6] << 16 | (DWORD)image[7] << 24;
    DWORD top = (DWORD)image[8] | (DWORD)image[9] << 8;
    put(name);
    put("=");
    put_hex(top);
    put(":");
    put_hex(high);
    put(":");
    put_hex(low);
    put("\r\n");
}

/* a / b を 80 ビットのまま計算して書く (いまの制御語の精度と丸めで丸める)。 */
static void divide_extended(const char *name, int a, int b) {
    unsigned char image[10];
    /* FILD b、FILD a、FDIVRP ST(1), ST(0) (DE F1: ST(1) = a / b)、FSTP。AT&T の fdivrp の綴りは向きが
     * 逆に読まれるので、命令はバイトで書く。 */
    __asm__ volatile("fildl %1\n\tfildl %2\n\t.byte 0xDE, 0xF1\n\tfstpt %0" : "=m"(image) : "m"(b), "m"(a));
    extended(name, image);
}

/* いまの丸めで整数へ (FISTP)。 */
static int to_int(double value) {
    int result;
    __asm__ volatile("fistpl %0" : "=m"(result) : "t"(value) : "st");
    return result;
}

static volatile double zero = 0.0;
static volatile double minus_one = -1.0;
static volatile double huge = 1e300;
static volatile double tiny = 1e-300;
static volatile double three = 3.0;
static volatile double sink;

static DWORD thread_control;

static DWORD WINAPI worker(LPVOID parameter) {
    unsigned short control;
    (void)parameter;
    __asm__ volatile("fnstcw %0" : "=m"(control));
    thread_control = control;
    return 0;
}

static void arithmetic(void) {
    volatile double third = 1.0 / 3.0;
    double sum = 0.0;
    double product = 1.0;
    int i;
    double root;
    for (i = 1; i <= 50; i++) {
        sum += 1.0 / (double)i;
        product *= 1.0 + 1.0 / (double)(i * 7);
    }
    bits("double.third", third);
    bits("double.harmonic", sum);
    bits("double.product", product);
    __asm__("fsqrt" : "=t"(root) : "0"(2.0));
    bits("double.sqrt2", root);
    bits("double.mixed", third * 3.0 - 1.0);
    line("double.less", (DWORD)(third < 0.3333333333333333));
    line("double.equal", (DWORD)(third * 3.0 == 1.0));
}

static void precision(void) {
    /* 既定 (53 ビット)、64 ビット、24 ビット。 */
    divide_extended("divide.default", 1, 3);
    set_control(0x037F);
    divide_extended("divide.extended", 1, 3);
    set_control(0x007F);
    divide_extended("divide.single", 1, 3);
    set_control(0x027F);
    state("after.precision");
}

static void rounding(void) {
    static const unsigned short modes[4] = {0x027F, 0x067F, 0x0A7F, 0x0E7F};
    static const char *names[4] = {"round.nearest", "round.down", "round.up", "round.zero"};
    int m;
    for (m = 0; m < 4; m++) {
        set_control(modes[m]);
        put(names[m]);
        put("=");
        put_hex((DWORD)to_int(2.5));
        put(" ");
        put_hex((DWORD)to_int(-2.5));
        put(" ");
        put_hex((DWORD)to_int(3.5));
        put(" ");
        put_hex((DWORD)to_int(-0.75));
        put("\r\n");
    }
    set_control(0x027F);
}

static void exceptions(void) {
    double result;
    clear_exceptions();
    result = 1.0 / zero;
    bits("masked.divide_by_zero", result);
    line("masked.divide_by_zero.status", (DWORD)(status_word() & 0x3Fu));
    clear_exceptions();
    __asm__ volatile("fsqrt" : "=t"(result) : "0"(minus_one));
    bits("masked.invalid", result);
    line("masked.invalid.status", (DWORD)(status_word() & 0x3Fu));
    clear_exceptions();
    result = huge * huge;
    bits("masked.overflow", result);
    line("masked.overflow.status", (DWORD)(status_word() & 0x3Fu));
    clear_exceptions();
    result = tiny * tiny;
    bits("masked.underflow", result);
    line("masked.underflow.status", (DWORD)(status_word() & 0x3Fu));
    clear_exceptions();
    sink = 1.0 / three;
    line("masked.inexact.status", (DWORD)(status_word() & 0x3Fu));
    clear_exceptions();
    line("masked.integer_overflow", (DWORD)to_int(huge));
    line("masked.integer_overflow.status", (DWORD)(status_word() & 0x3Fu));
    clear_exceptions();
}

static void integers(void) {
    volatile int small = -123456;
    volatile long long wide = -9007199254740993LL;
    long long back;
    double converted = (double)small;
    bits("int.from32", converted);
    bits("int.from64", (double)wide);
    back = (long long)((double)wide * 0.5);
    line("int.back64.low", (DWORD)back);
    line("int.back64.high", (DWORD)(back >> 32));
    line("int.truncated", (DWORD)(int)(-7.9 + zero));
}

static void comparisons(void) {
    volatile double nan_value = zero / zero;
    volatile double one = 1.0;
    line("compare.less", (DWORD)(zero < one));
    line("compare.greater", (DWORD)(zero > one));
    line("compare.nan_equal", (DWORD)(nan_value == nan_value));
    line("compare.nan_unordered", (DWORD)(nan_value != nan_value));
    line("compare.nan_less", (DWORD)(nan_value < one));
    clear_exceptions();
}

void entry(void) {
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x87: start\r\n");
    state("initial");
    arithmetic();
    precision();
    rounding();
    exceptions();
    integers();
    comparisons();
    state("final");
    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    WaitForSingleObject(thread, INFINITE);
    CloseHandle(thread);
    line("thread.control", thread_control);
    put("x87: done\r\n");
    ExitProcess(42);
}
