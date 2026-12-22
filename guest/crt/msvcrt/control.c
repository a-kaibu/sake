#include "internal.h"

/* ---- 浮動小数点数の制御語 (_controlfp) --------------------------------------------------------- */

/* float.h の番号の値 name (番号の中の欄は name_mask) と、制御語の値 bits (制御語の中の欄は bits_mask) の対応。 */
typedef struct {
    unsigned int name;
    unsigned int name_mask;
    unsigned int bits;
    unsigned int bits_mask;
} Field;

/* x87 の制御語。どの行にも合わない番号の精度 (_MCW_PC の 0x00030000) は 24 ビット、制御語の精度の 01 は番号の 0。 */
static const Field x87_fields[] = {
    /* 例外: 無効、非正規化数、0 での割り算、あふれ、消える値、不正確 (1 で止めない)。 */
    {0x00000010u, 0x00000010u, 0x0001u, 0x0001u},
    {0x00080000u, 0x00080000u, 0x0002u, 0x0002u},
    {0x00000008u, 0x00000008u, 0x0004u, 0x0004u},
    {0x00000004u, 0x00000004u, 0x0008u, 0x0008u},
    {0x00000002u, 0x00000002u, 0x0010u, 0x0010u},
    {0x00000001u, 0x00000001u, 0x0020u, 0x0020u},
    /* 精度: 24・53・64 ビット。 */
    {0x00020000u, 0x00030000u, 0x0000u, 0x0300u},
    {0x00010000u, 0x00030000u, 0x0200u, 0x0300u},
    {0x00000000u, 0x00030000u, 0x0300u, 0x0300u},
    /* 丸め: 下・上・0 へ (近い値へは、番号も制御語も 0)。 */
    {0x00000100u, 0x00000300u, 0x0400u, 0x0C00u},
    {0x00000200u, 0x00000300u, 0x0800u, 0x0C00u},
    {0x00000300u, 0x00000300u, 0x0C00u, 0x0C00u},
    /* 無限大の扱い。 */
    {0x00040000u, 0x00040000u, 0x1000u, 0x1000u},
};
#define X87_CONTROLLED 0x1F3Fu

/* SSE の制御語 (MXCSR)。 */
static const Field sse_fields[] = {
    {0x00000010u, 0x00000010u, 0x0080u, 0x0080u},
    {0x00080000u, 0x00080000u, 0x0100u, 0x0100u},
    {0x00000008u, 0x00000008u, 0x0200u, 0x0200u},
    {0x00000004u, 0x00000004u, 0x0400u, 0x0400u},
    {0x00000002u, 0x00000002u, 0x0800u, 0x0800u},
    {0x00000001u, 0x00000001u, 0x1000u, 0x1000u},
    {0x00000100u, 0x00000300u, 0x2000u, 0x6000u},
    {0x00000200u, 0x00000300u, 0x4000u, 0x6000u},
    {0x00000300u, 0x00000300u, 0x6000u, 0x6000u},
    /* 非正規化数: 答えも引数も 0 にする、引数だけ、答えだけ。 */
    {0x01000000u, 0x03000000u, 0x8040u, 0x8040u},
    {0x02000000u, 0x03000000u, 0x0040u, 0x8040u},
    {0x03000000u, 0x03000000u, 0x8000u, 0x8040u},
};
#define SSE_NAMES 0x0308031Fu

#define COUNT(fields) (sizeof(fields) / sizeof((fields)[0]))

static unsigned int names_of(const Field *fields, size_t count, unsigned int word) {
    unsigned int names = 0;
    size_t i;
    for (i = 0; i < count; i++) {
        if ((word & fields[i].bits_mask) == fields[i].bits) {
            names |= fields[i].name;
        }
    }
    return names;
}

static unsigned int bits_of(const Field *fields, size_t count, unsigned int names) {
    unsigned int word = 0;
    size_t i;
    for (i = 0; i < count; i++) {
        if ((names & fields[i].name_mask) == fields[i].name) {
            word |= fields[i].bits;
        }
    }
    return word;
}

#define DENORMAL_MASK 0x00080000u
/* x87 と SSE で例外の印か丸めが違う印 (_EM_AMBIGUOUS) と、比べる番号。 */
#define AMBIGUOUS 0x80000000u
#define SHARED_NAMES 0x0008031Fu

/* mask のビットを value にし、変えた後の x87 と SSE の制御語を合わせた番号を返す。非正規化数の例外の印は変えない。
 * 変わらない制御語は書かない。MXCSR を書くときは、起きた例外の印も消える。 */
unsigned int _controlfp(unsigned int value, unsigned int mask) {
    unsigned short control;
    unsigned int status;
    unsigned int now;
    unsigned int sse_now;
    unsigned int next;
    __asm__ volatile("fnstcw %0" : "=m"(control));
    __asm__ volatile("stmxcsr %0" : "=m"(status));
    mask &= ~DENORMAL_MASK;

    now = names_of(x87_fields, COUNT(x87_fields), control);
    next = (now & ~mask) | (value & mask);
    if (next != now) {
        control = (unsigned short)((control & ~X87_CONTROLLED) | bits_of(x87_fields, COUNT(x87_fields), next));
        __asm__ volatile("fldcw %0" : : "m"(control));
        now = names_of(x87_fields, COUNT(x87_fields), control);
    }

    sse_now = names_of(sse_fields, COUNT(sse_fields), status);
    next = (sse_now & ~mask) | (value & mask & SSE_NAMES);
    if (next != sse_now) {
        status = bits_of(sse_fields, COUNT(sse_fields), next);
        __asm__ volatile("ldmxcsr %0" : : "m"(status));
        sse_now = next;
    }
    return now | sse_now | (((now ^ sse_now) & SHARED_NAMES) != 0 ? AMBIGUOUS : 0);
}
