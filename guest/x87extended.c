/*
 * 64 ビットの精度の x87 の足し算・引き算・掛け算の端: 仮数の切り上げと偶数丸め、指数の差が 64 と 65 の寄せ、
 * 打ち消し、指数の両端 (非正規化数になる積と無限大になる和) の結果と状態語を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

/* 80 ビットの値: 仮数の下と上、符号と指数。 */
typedef struct {
    DWORD low;
    DWORD high;
    unsigned short top;
} Extended;

typedef struct {
    Extended x;
    Extended y;
} Pair;

static const Pair pairs[] = {
    /* 1 + 1、1 + 2^-64 (ちょうど半分、偶数へ)、仮数が奇数の相手との半分 (上へ)。 */
    {{0, 0x80000000u, 0x3FFF}, {0, 0x80000000u, 0x3FFF}},
    {{0, 0x80000000u, 0x3FFF}, {0, 0x80000000u, 0x3FBF}},
    {{1, 0x80000000u, 0x3FFF}, {0, 0x80000000u, 0x3FBF}},
    {{0, 0x80000000u, 0x3FFF}, {1, 0x80000000u, 0x3FBF}},
    /* 指数の差が 65 で、1.0 から引くと一桁左へ寄るので、落ちたビットが半分かどうかを決める。 */
    {{0, 0x80000000u, 0x4100}, {0, 0x80000000u, 0x40BF}},
    {{0, 0x80000000u, 0x4100}, {1, 0x80000000u, 0x40BF}},
    {{0, 0x80000000u, 0x4100}, {3, 0x80000000u, 0x40BF}},
    /* 指数の差が 127・128・200。 */
    {{0, 0x80000000u, 0x4100}, {1, 0x80000000u, 0x4081}},
    {{0, 0x80000000u, 0x4100}, {1, 0x80000000u, 0x4080}},
    {{0xFFFFFFFFu, 0xFFFFFFFFu, 0x4100}, {1, 0x80000000u, 0x4038}},
    /* 打ち消し (差が 0、最下位の 1 ビット、指数の差が 1)。 */
    {{0x12345678u, 0x9ABCDEF0u, 0x4000}, {0x12345678u, 0x9ABCDEF0u, 0x4000}},
    {{0x12345679u, 0x9ABCDEF0u, 0x4000}, {0x12345678u, 0x9ABCDEF0u, 0x4000}},
    {{0, 0x80000000u, 0x4000}, {0xFFFFFFFFu, 0xFFFFFFFFu, 0x3FFF}},
    /* 切り上げで仮数があふれる和。 */
    {{0xFFFFFFFFu, 0xFFFFFFFFu, 0x3FFF}, {0, 0x80000000u, 0x3FBF}},
    /* 切り上げで仮数があふれる積: 指数が非正規化数との境・通常・無限大の手前。 */
    {{0xC386BBC4u, 0x8813E268u, 0x0001}, {0x363035A2u, 0xF0CDBBC9u, 0x3FFE}},
    {{0xC386BBC4u, 0x8813E268u, 0x3FFF}, {0x363035A2u, 0xF0CDBBC9u, 0x3FFF}},
    {{0xC386BBC4u, 0x8813E268u, 0x7FFE}, {0x363035A2u, 0xF0CDBBC9u, 0x3FFF}},
    {{0xC386BBC4u, 0x8813E268u, 0x7FFD}, {0x363035A2u, 0xF0CDBBC9u, 0x3FFF}},
    /* 最大の値どうし (上位桁あふれ)、最小の正規化数の引き算と掛け算 (下位桁あふれ)、負の値。 */
    {{0xFFFFFFFFu, 0xFFFFFFFFu, 0x7FFE}, {0xFFFFFFFFu, 0xFFFFFFFFu, 0x7FFE}},
    {{1, 0x80000000u, 0x0001}, {0, 0x80000000u, 0x0001}},
    {{0xAAAAAAABu, 0xAAAAAAAAu, 0x2000}, {0, 0xC0000000u, 0x1FFF}},
    {{0xAAAAAAABu, 0xAAAAAAAAu, 0xC000}, {0xFFFFFFFFu, 0x80000000u, 0x3FF0}},
};

static void put_extended(const unsigned char *image) {
    DWORD low = (DWORD)image[0] | (DWORD)image[1] << 8 | (DWORD)image[2] << 16 | (DWORD)image[3] << 24;
    DWORD high = (DWORD)image[4] | (DWORD)image[5] << 8 | (DWORD)image[6] << 16 | (DWORD)image[7] << 24;
    put_hex((DWORD)image[8] | (DWORD)image[9] << 8);
    put(":");
    put_hex(high);
    put(":");
    put_hex(low);
}

static void image_of(const Extended *value, unsigned char *image) {
    int i;
    for (i = 0; i < 4; i++) {
        image[i] = (unsigned char)(value->low >> (8 * i));
        image[4 + i] = (unsigned char)(value->high >> (8 * i));
    }
    image[8] = (unsigned char)value->top;
    image[9] = (unsigned char)(value->top >> 8);
}

/* FLD x、FLD y、演算 ST(1), ST(0) (FADDP・FSUBP・FMULP はバイトで書く)、FNSTSW、FSTP。 */
#define BINARY(opcode)                                                                                         \
    __asm__ volatile("fnclex\n\tfldt %2\n\tfldt %3\n\t.byte 0xDE, " opcode "\n\tfnstsw %1\n\tfstpt %0"        \
                     : "=m"(result), "=m"(status)                                                              \
                     : "m"(x), "m"(y))

static void one(const char *name, int operation, const Pair *pair, DWORD index) {
    unsigned char x[10];
    unsigned char y[10];
    unsigned char result[10];
    unsigned short status;
    image_of(&pair->x, x);
    image_of(&pair->y, y);
    if (operation == 0) {
        BINARY("0xC1");
    } else if (operation == 1) {
        BINARY("0xE9");
    } else {
        BINARY("0xC9");
    }
    put(name);
    put(" ");
    put_hex(index);
    put(" ");
    put_extended(result);
    put(" status=");
    put_hex(status & 0xFFFFu);
    put("\r\n");
}

void entry(void) {
    unsigned short control = 0x037F;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x87extended: start\r\n");
    __asm__ volatile("fninit\n\tfldcw %0" : : "m"(control));
    for (i = 0; i < sizeof(pairs) / sizeof(pairs[0]); i++) {
        one("add", 0, &pairs[i], i);
        one("sub", 1, &pairs[i], i);
        one("mul", 2, &pairs[i], i);
    }
    put("x87extended: done\r\n");
    ExitProcess(42);
}
