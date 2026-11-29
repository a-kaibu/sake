#include "internal.h"

/* ---- 文字から浮動小数点数 (atof) ------------------------------------------------------------ */

/* Windows の msvcrt の atof と同じ手順: 空白、符号、数字の列 (小数点を含んでよい)、指数 (e・E・d・D の
 * 後に符号と数字) を読む。有効数字は先頭の 21 桁だけを使い、それより先の数字は桁の位置だけを数える
 * (msvcrt の __strgtold12 の MAX_MAN_DIGITS)。21 桁の整数 D と 10 の指数 n から D * 10^n を多倍長の
 * 整数の割り算で正確に求め、double へ最も近い偶数への丸めで丸める。 */

#define MANTISSA_DIGITS 21

/* m (10 億より小さい) を掛ける。 */
static void big_multiply(Big *big, unsigned int m) {
    unsigned int carry = 0;
    int i;
    for (i = 0; i < big->used; i++) {
        unsigned long long product = (unsigned long long)big->limb[i] * m + carry;
        big->limb[i] = (unsigned int)product;
        carry = (unsigned int)(product >> 32);
    }
    if (carry != 0 && big->used < LIMBS) {
        big->limb[big->used++] = carry;
    }
}

static void big_add_small(Big *big, unsigned int value) {
    int i;
    for (i = 0; i < LIMBS && value != 0; i++) {
        big->limb[i] += value;
        value = big->limb[i] < value ? 1u : 0u;
    }
    big_trim(big);
}

static void big_multiply_power_of_ten(Big *big, int power) {
    while (power >= 9) {
        big_multiply(big, 1000000000u);
        power -= 9;
    }
    while (power > 0) {
        big_multiply(big, 10u);
        power--;
    }
}

static int big_bits(const Big *big) {
    int bits;
    unsigned int top;
    if (big->used == 0) {
        return 0;
    }
    top = big->limb[big->used - 1];
    bits = (big->used - 1) * 32;
    while (top != 0) {
        bits++;
        top >>= 1;
    }
    return bits;
}

static int big_compare(const Big *a, const Big *b) {
    int i;
    if (a->used != b->used) {
        return a->used < b->used ? -1 : 1;
    }
    for (i = a->used - 1; i >= 0; i--) {
        if (a->limb[i] != b->limb[i]) {
            return a->limb[i] < b->limb[i] ? -1 : 1;
        }
    }
    return 0;
}

/* a から b (a 以下) を引く。 */
static void big_subtract(Big *a, const Big *b) {
    unsigned int borrow = 0;
    int i;
    for (i = 0; i < a->used; i++) {
        unsigned long long difference = (unsigned long long)a->limb[i] - b->limb[i] - borrow;
        a->limb[i] = (unsigned int)difference;
        borrow = (unsigned int)(difference >> 63);
    }
    big_trim(a);
}

/* num / den (2^56 より小さい) を返し、余りが 0 でないかを rest に書く。num を壊す。 */
static unsigned long long big_quotient(Big *num, const Big *den, int *rest) {
    unsigned long long quotient = 0;
    int bit;
    Big part = *den;
    big_shift_left(&part, 56);
    for (bit = 56; bit >= 0; bit--) {
        if (big_compare(num, &part) >= 0) {
            big_subtract(num, &part);
            quotient |= 1ull << bit;
        }
        big_shift_right(&part, 1);
    }
    *rest = num->used != 0;
    return quotient;
}

/* digits (0 から 21 桁) * 10^power を double の bits にする (符号を除く)。 */
static unsigned long long scale_decimal(const char *digits, int count, int power) {
    Big num;
    Big den;
    int shift;
    int length;
    int exponent;
    int drop;
    int rest;
    unsigned long long quotient;
    unsigned long long mantissa;
    unsigned long long dropped;
    unsigned long long half;
    unsigned long long total;
    int i;
    big_set(&num, 0, 0);
    for (i = 0; i < count; i++) {
        big_multiply(&num, 10u);
        big_add_small(&num, (unsigned int)(digits[i] - '0'));
    }
    if (num.used == 0 || count + power < -330) {
        return 0;
    }
    if (count + power > 310) {
        return 0x7FF0000000000000ull;
    }
    big_set(&den, 0, 1);
    if (power >= 0) {
        big_multiply_power_of_ten(&num, power);
    } else {
        big_multiply_power_of_ten(&den, -power);
    }
    /* 商が 2^54 以上 2^56 より小さくなるように、num か den を 2 の冪でずらす (値は quotient * 2^-shift)。 */
    shift = 55 - (big_bits(&num) - big_bits(&den));
    if (shift > 0) {
        big_shift_left(&num, shift);
    } else {
        big_shift_left(&den, -shift);
    }
    quotient = big_quotient(&num, &den, &rest);
    length = 0;
    for (mantissa = quotient; mantissa != 0; mantissa >>= 1) {
        length++;
    }
    exponent = length - 1 - shift;
    drop = length - 53;
    if (exponent < -1022) {
        drop += -1022 - exponent;
    }
    if (drop > 60) {
        return 0;
    }
    mantissa = quotient >> drop;
    dropped = quotient & ((1ull << drop) - 1u);
    half = 1ull << (drop - 1);
    if (dropped > half || (dropped == half && (rest || (mantissa & 1u) != 0))) {
        mantissa++;
    }
    if (exponent < -1022) {
        /* 非正規化数 (丸めて 2^52 になれば最も小さい正規化数)。 */
        return mantissa;
    }
    /* mantissa は隠れた 1 を含むので、指数の欄に 1 を足す (丸めて 2^53 になれば更に 1)。 */
    total = ((unsigned long long)(exponent + 1022) << 52) + mantissa;
    return total >= 0x7FF0000000000000ull ? 0x7FF0000000000000ull : total;
}

double atof(const char *text) {
    char digits[MANTISSA_DIGITS];
    int count = 0;
    int power = 0;
    int negative = 0;
    int seen = 0;
    unsigned long long bits;
    double value;
    const unsigned char *p = (const unsigned char *)text;
    while (isspace(*p)) {
        p++;
    }
    if (*p == '+' || *p == '-') {
        negative = *p == '-';
        p++;
    }
    for (; *p >= '0' && *p <= '9'; p++) {
        seen = 1;
        if (count == 0 && *p == '0') {
            continue;
        }
        if (count < MANTISSA_DIGITS) {
            digits[count++] = (char)*p;
        } else {
            power++;
        }
    }
    if (*p == '.') {
        for (p++; *p >= '0' && *p <= '9'; p++) {
            seen = 1;
            if (count == 0 && *p == '0') {
                power--;
                continue;
            }
            if (count < MANTISSA_DIGITS) {
                digits[count++] = (char)*p;
                power--;
            }
        }
    }
    if (seen && (*p == 'e' || *p == 'E' || *p == 'd' || *p == 'D')) {
        int exponent = 0;
        int exponent_negative = 0;
        p++;
        if (*p == '+' || *p == '-') {
            exponent_negative = *p == '-';
            p++;
        }
        for (; *p >= '0' && *p <= '9'; p++) {
            if (exponent < 100000) {
                exponent = exponent * 10 + (*p - '0');
            }
        }
        power += exponent_negative ? -exponent : exponent;
    }
    bits = scale_decimal(digits, count, power);
    if (negative) {
        bits |= 0x8000000000000000ull;
    }
    memcpy(&value, &bits, sizeof(value));
    return value;
}
