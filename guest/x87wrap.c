/*
 * 隠していない x87 の上位桁あふれ・下位桁あふれ (Intel SDM 8.5.3・8.5.4): 命令は止まらずに例外を待たせ、行き先には
 * 指数を 24576 (0x6000) ずらして丸めた値を書く。隠した上位桁あふれは無限大を書く。
 *
 * 隠していない 0 での割り算と無効な演算は、行き先を書かない (ST(0) は割る前の値のまま)。
 *
 * 2^16383 か 2^-16382 を自身と掛け (FMUL ST(0), ST(0))、1 か 0 を 0 で割り (FDIV ST(0), ST(1))、FNSAVE
 * (待たない) で状態語と ST(0) を読む。FNSAVE は FPU を初期化するので、待たせた例外は始まらない。
 */
#include "out.h"

int _fltused = 0;

/* 1.0 × 2^16383 と 1.0 × 2^-16382 (80 ビットの形、下位のバイトから)。 */
static const unsigned char big[10] = {0, 0, 0, 0, 0, 0, 0, 0x80, 0xFE, 0x7F};
static const unsigned char tiny[10] = {0, 0, 0, 0, 0, 0, 0, 0x80, 0x01, 0x00};

/* 32 ビットの形の FNSAVE の像 (108 バイト)。ST(0) は 28 バイト目から。 */
typedef struct {
    DWORD control;
    DWORD status;
    DWORD rest[5];
    unsigned char registers[80];
} Saved;

static DWORD dword_at(const unsigned char *bytes) {
    return (DWORD)bytes[0] | (DWORD)bytes[1] << 8 | (DWORD)bytes[2] << 16 | (DWORD)bytes[3] << 24;
}

static void show(const char *name, const Saved *saved_state) {
    const Saved saved = *saved_state;
    put(name);
    line(".status", saved.status & 0xFFFF);
    put(name);
    line(".exponent", (DWORD)saved.registers[8] | (DWORD)saved.registers[9] << 8);
    put(name);
    line(".high", dword_at(saved.registers + 4));
    put(name);
    line(".low", dword_at(saved.registers));
}

static void square(const char *name, unsigned short control, const unsigned char *value) {
    Saved saved;
    __asm__ volatile("fninit\n\tfldcw %1\n\tfldt %2\n\tfmul %%st(0), %%st(0)\n\tfnsave %0" : "=m"(saved) : "m"(control), "m"(*(const unsigned char(*)[10])value));
    show(name, &saved);
}

/* ST(0) = 1 か 0、ST(1) = 0 として ST(0) ÷ ST(1)。 */
static void divide(const char *name, unsigned short control, int one) {
    Saved saved;
    if (one) {
        __asm__ volatile("fninit\n\tfldcw %1\n\tfldz\n\tfld1\n\tfdiv %%st(1), %%st(0)\n\tfnsave %0" : "=m"(saved) : "m"(control));
    } else {
        __asm__ volatile("fninit\n\tfldcw %1\n\tfldz\n\tfldz\n\tfdiv %%st(1), %%st(0)\n\tfnsave %0" : "=m"(saved) : "m"(control));
    }
    show(name, &saved);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    square("overflow.unmasked", 0x0377, big);
    square("overflow.masked", 0x037F, big);
    square("underflow.unmasked", 0x036F, tiny);
    square("underflow.masked", 0x037F, tiny);
    divide("zero.unmasked", 0x037B, 1);
    divide("zero.masked", 0x037F, 1);
    divide("invalid.unmasked", 0x037E, 0);
    divide("invalid.masked", 0x037F, 0);
    ExitProcess(42);
}
