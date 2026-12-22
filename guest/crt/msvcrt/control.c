#include "internal.h"

/* ---- 浮動小数点数の制御語 (_controlfp) --------------------------------------------------------- */

/* float.h の番号と x87 の制御語のビットの対応 (例外の印は 1 で止めない)。 */
static const struct {
    unsigned int name;
    unsigned int mask;
    unsigned short control;
    unsigned short control_mask;
} control_bits[] = {
    /* 例外: 無効、非正規化数、0 での割り算、あふれ、消える値、不正確。 */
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
    /* 丸め: 近い値・下・上・0 へ。 */
    {0x00000000u, 0x00000300u, 0x0000u, 0x0C00u},
    {0x00000100u, 0x00000300u, 0x0400u, 0x0C00u},
    {0x00000200u, 0x00000300u, 0x0800u, 0x0C00u},
    {0x00000300u, 0x00000300u, 0x0C00u, 0x0C00u},
    /* 無限大の扱い。 */
    {0x00040000u, 0x00040000u, 0x1000u, 0x1000u},
};

#define CONTROL_COUNT (sizeof control_bits / sizeof control_bits[0])
#define DENORMAL_MASK 0x00080000u

/* mask のビットを value にし、変えた後の値を float.h の番号で返す。非正規化数の例外の印は変えない。 */
unsigned int _controlfp(unsigned int value, unsigned int mask) {
    unsigned short control;
    unsigned int now = 0;
    unsigned int after = 0;
    size_t i;
    __asm__ volatile("fnstcw %0" : "=m"(control));
    for (i = 0; i < CONTROL_COUNT; i++) {
        if ((control & control_bits[i].control_mask) == control_bits[i].control) {
            now |= control_bits[i].name;
        }
    }
    mask &= ~DENORMAL_MASK;
    now = (now & ~mask) | (value & mask);
    for (i = 0; i < CONTROL_COUNT; i++) {
        if ((now & control_bits[i].mask) == control_bits[i].name) {
            after |= control_bits[i].control;
        }
    }
    control = (unsigned short)((control & ~0x1F3Fu) | after);
    __asm__ volatile("fldcw %0" : : "m"(control));
    return now;
}
