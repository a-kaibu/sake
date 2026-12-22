#include "internal.h"

/* ---- 数の読み取り ("C" のロケール) -------------------------------------------------------- */

#define FLAG_UNSIGNED 1
#define FLAG_NEGATIVE 2
#define FLAG_OVERFLOW 4
#define FLAG_DIGIT 8

/* 読む数の幅: 符号なしの最大と、符号つきの最大。 */
typedef struct {
    u64 unsigned_max;
    u64 signed_max;
} Width;

static const Width WIDTH32 = {0xFFFFFFFFull, 0x7FFFFFFFull};
static const Width WIDTH64 = {0xFFFFFFFFFFFFFFFFull, 0x7FFFFFFFFFFFFFFFull};

/* *number を *number * base + digit にする。most を越えるなら変えずに 0。64 ビットの割り算を
 * 使わず、32 ビットずつの掛け算の繰り上がりで越えたかを見る。 */
static int append_digit(u64 *number, unsigned int base, unsigned int digit, u64 most) {
    u64 low = (*number & 0xFFFFFFFFull) * base + digit;
    u64 high = (*number >> 32) * base + (low >> 32);
    u64 value;
    if ((high >> 32) != 0) {
        return 0;
    }
    value = (high << 32) | (low & 0xFFFFFFFFull);
    if (value > most) {
        return 0;
    }
    *number = value;
    return 1;
}

/* 数字でない字の値 (どの基数よりも大きい)。 */
#define NO_DIGIT 0xFFFFu

/* ASCII の字を、36 までの基数の数字として読んだ値。 */
static unsigned int byte_digit(int c) {
    if (c >= '0' && c <= '9') {
        return (unsigned int)(c - '0');
    }
    if (c >= 'a' && c <= 'z') {
        return (unsigned int)(c - 'a' + 10);
    }
    return c >= 'A' && c <= 'Z' ? (unsigned int)(c - 'A' + 10) : NO_DIGIT;
}

/* zero から続く十字の一つなら、その値を返す。 */
#define TEN_FROM(zero) \
    if (c >= (zero) && c < (zero) + 10) { \
        return (unsigned int)(c - (zero)); \
    }

/* ASCII の他に、msvcrt は次の並びを 0 から 9 と読む。英字は ASCII だけ。 */
static unsigned int unit_digit(int c) {
    if (c < 0x80) {
        return byte_digit(c);
    }
    TEN_FROM(0xFF10)
    /* 他の並びは 0x660 から 0x1819 の間だけにある (漢字と仮名はここで終わる)。 */
    if (c < 0x0660 || c > 0x1819) {
        return NO_DIGIT;
    }
    TEN_FROM(0x0660)
    TEN_FROM(0x06F0)
    TEN_FROM(0x0966)
    TEN_FROM(0x09E6)
    TEN_FROM(0x0A66)
    TEN_FROM(0x0AE6)
    TEN_FROM(0x0B66)
    TEN_FROM(0x0C66)
    TEN_FROM(0x0CE6)
    TEN_FROM(0x0D66)
    TEN_FROM(0x0E50)
    TEN_FROM(0x0ED0)
    TEN_FROM(0x0F20)
    TEN_FROM(0x1040)
    TEN_FROM(0x17E0)
    TEN_FROM(0x1810)
    return NO_DIGIT;
}

/* 範囲を越えた値の端。 */
static u64 edge(int flags, const Width *width) {
    if (flags & FLAG_UNSIGNED) {
        return width->unsigned_max;
    }
    return width->signed_max + ((flags & FLAG_NEGATIVE) ? 1u : 0u);
}

#include "bytes.h"
#include "digits.h"
#include "unnamed.h"

#include "units.h"
#include "digits.h"
#include "unnamed.h"

/* ---- 数の書き出し -------------------------------------------------------------------------- */

/* 上の語 rest と下の語 low の 64 ビットを base で割った商を *low に書き、余りを返す。i386 の div 一つで、商が 32 ビットに収まるよう
 * 呼ぶ側が rest < base にする。base が 0 なら割り算の例外が起きる (Windows の _itoa と同じ)。 */
static unsigned int divide_step(unsigned int rest, unsigned int *low, unsigned int base) {
#ifdef SAKE_PROOF
    u64 whole = ((u64)rest << 32) | *low;
    __CPROVER_assert(rest < base, "商が 32 ビットに収まる");
    *low = (unsigned int)(whole / base);
    return (unsigned int)(whole % base);
#else
    __asm__("divl %2" : "+a"(*low), "+d"(rest) : "rm"(base) : "cc");
    return rest;
#endif
}

/* *value を base で割って書き換え、余りを返す (64 ビットの割り算の助けを使わない)。 */
unsigned int divide(u64 *value, unsigned int base) {
    unsigned int high = (unsigned int)(*value >> 32);
    unsigned int low = (unsigned int)*value;
    unsigned int rest = 0;
    /* 上の語が空なら割り算は一回で済む。 */
    if (high != 0) {
        rest = divide_step(0, &high, base);
    }
    rest = divide_step(rest, &low, base);
    *value = ((u64)high << 32) | low;
    return rest;
}

#include "bytes.h"
#include "radix.h"
#include "unnamed.h"

#include "units.h"
#include "radix.h"
#include "unnamed.h"

/* ---- 絶対値と商と余り ---------------------------------------------------------------------- */

/* 一番小さい値はそのまま返す。 */
int abs(int value) {
    return value < 0 ? (int)(0u - (unsigned int)value) : value;
}

long labs(long value) {
    return value < 0 ? (long)(0ul - (unsigned long)value) : value;
}

/* 0 の向きへ丸めた商と余り。EDX:EAX で返す。 */
typedef struct {
    int quotient;
    int remainder;
} Quotient;

Quotient div(int value, int by) {
    Quotient result;
    result.quotient = value / by;
    result.remainder = value % by;
    return result;
}

Quotient ldiv(long value, long by) {
    return div((int)value, (int)by);
}
