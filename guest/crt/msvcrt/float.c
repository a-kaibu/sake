#include "internal.h"

/* ---- 浮動小数点数の文字への変換 (fprintf の e・f・g) ---------------------------------------------- */

/* Windows の msvcrt と同じく、まず値を有効数字 17 桁の文字の列と小数点の位置にし (msvcrt の _fltout)、
 * 求める桁でその列を四捨五入する (_fptostr)。17 桁より先は 0 になる。無限大と NaN は "1#INF"・
 * "1#QNAN"・"1#SNAN"・"1#IND" を同じ列の規則で丸める (%.2f の無限大が 1.#J になるのも同じ)。
 *
 * 17 桁は値を多倍長の整数で正確に展開して求め、18 桁目で四捨五入する。64 ビットの割り算の助けは
 * 使わず、32 ビットの桁と 16 ビットずつの割り算で計算する。 */

#define LIMBS 40
#define SIGNIFICANT 17

typedef struct {
    unsigned int limb[LIMBS];
    int used;
} Big;

typedef struct {
    char sign;
    int decpt;
    /* 有効数字 (最大 17 文字と 0)、または特別な値の列。 */
    char mantissa[SIGNIFICANT + 2];
} Decimal;

static void big_set(Big *big, unsigned int high, unsigned int low) {
    memset(big, 0, sizeof(Big));
    big->limb[0] = low;
    big->limb[1] = high;
    big->used = high != 0 ? 2 : low != 0 ? 1 : 0;
}

/* used を、桁 top より下で 0 でない一番上の桁の次にする (top から上の桁は 0)。 */
static void big_trim_from(Big *big, int top) {
    big->used = top;
    while (big->used > 0 && big->limb[big->used - 1] == 0) {
        big->used--;
    }
}

static void big_trim(Big *big) {
    big_trim_from(big, LIMBS);
}

/* 下の bits ビットだけを残す。 */
static void big_keep_low(Big *big, int bits) {
    int i;
    for (i = 0; i < LIMBS; i++) {
        int from = i * 32;
        if (from >= bits) {
            big->limb[i] = 0;
        } else if (bits - from < 32) {
            big->limb[i] &= (1u << (bits - from)) - 1u;
        }
    }
    big_trim(big);
}

static void big_shift_right(Big *big, int bits) {
    int words = bits / 32;
    int rest = bits % 32;
    int i;
    /* used より上の桁は 0 なので、used の桁までを動かせば足りる。 */
    for (i = 0; i < big->used; i++) {
        unsigned int value = 0;
        int from = i + words;
        if (from < LIMBS) {
            value = big->limb[from] >> rest;
            if (rest != 0 && from + 1 < LIMBS) {
                value |= big->limb[from + 1] << (32 - rest);
            }
        }
        big->limb[i] = value;
    }
    big_trim_from(big, big->used);
}

static void big_shift_left(Big *big, int bits) {
    int words = bits / 32;
    int rest = bits % 32;
    int top = big->used + words < LIMBS - 1 ? big->used + words : LIMBS - 1;
    int i;
    for (i = top; i >= 0; i--) {
        unsigned int value = 0;
        int from = i - words;
        if (from >= 0) {
            value = big->limb[from] << rest;
            if (rest != 0 && from >= 1) {
                value |= big->limb[from - 1] >> (32 - rest);
            }
        }
        big->limb[i] = value;
    }
    big_trim_from(big, top + 1);
}

/* 10000 で割り、余りを返す (16 ビットずつの長い割り算)。 */
static unsigned int big_divide_10000(Big *big) {
    unsigned int rest = 0;
    int i;
    for (i = big->used - 1; i >= 0; i--) {
        unsigned int high = (rest << 16) | (big->limb[i] >> 16);
        unsigned int low;
        rest = high % 10000u;
        low = (rest << 16) | (big->limb[i] & 0xFFFFu);
        rest = low % 10000u;
        big->limb[i] = ((high / 10000u) << 16) | (low / 10000u);
    }
    while (big->used > 0 && big->limb[big->used - 1] == 0) {
        big->used--;
    }
    return rest;
}

/* 10 を掛け、bits ビットより上にあふれた分 (0〜9) を返して取り除く (値は bits ビットに収まっている)。 */
static unsigned int big_times_10(Big *big, int bits) {
    unsigned int carry = 0;
    int words = bits / 32;
    int rest = bits % 32;
    unsigned int digit;
    int i;
    for (i = 0; i <= words + 1 && i < LIMBS; i++) {
        unsigned long long product = (unsigned long long)big->limb[i] * 10u + carry;
        big->limb[i] = (unsigned int)product;
        carry = (unsigned int)(product >> 32);
    }
    if (rest == 0) {
        digit = big->limb[words];
        big->limb[words] = 0;
    } else {
        digit = big->limb[words] >> rest;
        if (words + 1 < LIMBS) {
            digit |= big->limb[words + 1] << (32 - rest);
            big->limb[words + 1] = 0;
        }
        big->limb[words] &= (1u << rest) - 1u;
    }
    return digit;
}

/* 値を有効数字 17 桁と小数点の位置にする (msvcrt の _fltout)。 */
static void decompose(double value, Decimal *out) {
    unsigned int bits[2];
    unsigned int high;
    unsigned int low;
    int exponent;
    char digits[SIGNIFICANT + 2];
    int count = 0;
    int decpt = 0;
    Big integer;
    memcpy(bits, &value, sizeof(bits));
    low = bits[0];
    high = bits[1];
    out->sign = (high & 0x80000000u) != 0 ? '-' : ' ';
    exponent = (int)((high >> 20) & 0x7FFu);
    high &= 0xFFFFFu;
    if (exponent == 0x7FF) {
        const char *special;
        if (high == 0 && low == 0) {
            special = "1#INF";
        } else if ((high & 0x80000u) == 0) {
            special = "1#SNAN";
        } else if (out->sign == '-' && high == 0x80000u && low == 0) {
            special = "1#IND";
        } else {
            special = "1#QNAN";
        }
        memcpy(out->mantissa, special, strlen(special) + 1);
        out->decpt = 1;
        return;
    }
    if (exponent == 0 && high == 0 && low == 0) {
        /* 0 の小数点の位置は 0 (%#g が小数点より下に精度の数だけ 0 を書く)。 */
        out->mantissa[0] = '0';
        out->mantissa[1] = 0;
        out->decpt = 0;
        return;
    }
    if (exponent == 0) {
        exponent = 1;
    } else {
        high |= 0x100000u;
    }
    /* 値は (high:low) * 2^(exponent - 1075)。整数の部分と、fraction_bits ビットの小数の部分に分ける。 */
    exponent -= 1075;
    big_set(&integer, high, low);
    {
        Big fraction;
        int fraction_bits = 0;
        big_set(&fraction, 0, 0);
        if (exponent >= 0) {
            big_shift_left(&integer, exponent);
        } else {
            fraction_bits = -exponent;
            fraction = integer;
            big_keep_low(&fraction, fraction_bits);
            big_shift_right(&integer, fraction_bits);
        }
        if (integer.used != 0) {
            /* 整数の部分の桁 (下から 4 桁ずつ)。 */
            char groups[400];
            int n = 0;
            int i;
            while (integer.used != 0) {
                unsigned int group = big_divide_10000(&integer);
                for (i = 0; i < 4; i++) {
                    groups[n++] = (char)('0' + group % 10u);
                    group /= 10u;
                }
            }
            while (n > 0 && groups[n - 1] == '0') {
                n--;
            }
            decpt = n;
            for (i = n - 1; i >= 0 && count < SIGNIFICANT + 1; i--) {
                digits[count++] = groups[i];
            }
        }
        while (count < SIGNIFICANT + 1 && fraction_bits > 0 && (count > 0 || fraction.used != 0)) {
            unsigned int digit = big_times_10(&fraction, fraction_bits);
            if (count == 0 && digit == 0) {
                decpt--;
                continue;
            }
            digits[count++] = (char)('0' + digit);
        }
    }
    while (count < SIGNIFICANT + 1) {
        digits[count++] = '0';
    }
    /* 18 桁目で四捨五入する。 */
    if (digits[SIGNIFICANT] >= '5') {
        int i = SIGNIFICANT - 1;
        while (i >= 0 && digits[i] == '9') {
            digits[i--] = '0';
        }
        if (i < 0) {
            digits[0] = '1';
            decpt++;
        } else {
            digits[i]++;
        }
    }
    count = SIGNIFICANT;
    while (count > 1 && digits[count - 1] == '0') {
        count--;
    }
    memcpy(out->mantissa, digits, (size_t)count);
    out->mantissa[count] = 0;
    out->decpt = decpt;
}

/* 有効数字の列を digits 文字にして buffer に書き、四捨五入する (msvcrt の _fptostr)。繰り上がれば
 * 小数点の位置を一つ進める。 */
static void round_digits(char *buffer, int digits, Decimal *value) {
    char *p = buffer;
    const char *mantissa = value->mantissa;
    *p++ = '0';
    while (digits > 0) {
        *p++ = *mantissa != 0 ? *mantissa++ : '0';
        digits--;
    }
    *p = 0;
    if (digits >= 0 && *mantissa >= '5') {
        p--;
        while (*p == '9') {
            *p-- = '0';
        }
        *p += 1;
    }
    if (*buffer == '1') {
        value->decpt++;
    } else {
        memmove(buffer, buffer + 1, strlen(buffer + 1) + 1);
    }
}

/* p から先を n 文字右へずらす。 */
static void shift_right(char *p, int n) {
    if (n > 0) {
        memmove(p + n, p, strlen(p) + 1);
    }
}

/* 指数の形 (d.ddde+ddd)。rounded なら有効数字は既に buffer にある。 */
static void to_exponent(char *buffer, int ndec, int caps, Decimal *value, int rounded) {
    char *p = buffer;
    int exponent;
    if (!rounded) {
        round_digits(buffer + (value->sign == '-') + (ndec > 0), ndec + 1, value);
    } else {
        shift_right(buffer + (value->sign == '-'), ndec > 0);
    }
    if (value->sign == '-') {
        *p++ = '-';
    }
    if (ndec > 0) {
        *p = *(p + 1);
        *(++p) = '.';
    }
    p += ndec + 1;
    memcpy(p, "e+000", 6);
    if (caps) {
        *p = 'E';
    }
    p++;
    if (value->mantissa[0] != '0') {
        exponent = value->decpt - 1;
        if (exponent < 0) {
            exponent = -exponent;
            *p = '-';
        }
        p++;
        if (exponent >= 100) {
            *p = (char)(*p + exponent / 100);
            exponent %= 100;
        }
        p++;
        if (exponent >= 10) {
            *p = (char)(*p + exponent / 10);
            exponent %= 10;
        }
        p++;
        *p = (char)(*p + exponent);
    }
}

/* 小数の形 (ddd.ddd)。rounded なら数字は既に buffer にある。 */
static void to_fixed(char *buffer, int ndec, Decimal *value, int rounded) {
    char *p = buffer;
    if (!rounded) {
        round_digits(buffer + (value->sign == '-'), value->decpt + ndec, value);
    }
    if (value->sign == '-') {
        *p++ = '-';
    }
    if (value->decpt <= 0) {
        shift_right(p, 1);
        *p++ = '0';
    } else {
        p += value->decpt;
    }
    if (ndec > 0) {
        shift_right(p, 1);
        *p++ = '.';
        if (value->decpt < 0) {
            int zeros = rounded || ndec >= -value->decpt ? -value->decpt : ndec;
            shift_right(p, zeros);
            memset(p, '0', (size_t)zeros);
        }
    }
}

/* g の後ろの 0 と、残らなければ小数点を除く (msvcrt の _cropzeros)。 */
static void crop_zeros(char *buffer) {
    char *stop;
    while (*buffer != 0 && *buffer != '.') {
        buffer++;
    }
    if (*buffer++ != 0) {
        while (*buffer != 0 && *buffer != 'e' && *buffer != 'E') {
            buffer++;
        }
        stop = buffer--;
        while (*buffer == '0') {
            buffer--;
        }
        if (*buffer == '.') {
            buffer--;
        }
        while ((*++buffer = *stop++) != 0) {
        }
    }
}

/* 小数点が無ければ、指数の前か終わりに足す (msvcrt の _forcdecpt)。 */
static void force_point(char *buffer) {
    while (*buffer != 0 && *buffer != '.' && *buffer != 'e' && *buffer != 'E' && *buffer != 'p' && *buffer != 'P') {
        buffer++;
    }
    if (*buffer == '.') {
        return;
    }
    shift_right(buffer, 1);
    *buffer = '.';
}

/* 16 進の指数の形の、指数の前まで書いた *at に p と十進の指数を書く。 */
static void add_power(char *at, int caps, int power) {
    char digits[4];
    int count = 0;
    *at++ = caps ? 'P' : 'p';
    *at++ = power < 0 ? '-' : '+';
    power = power < 0 ? -power : power;
    do {
        digits[count++] = (char)('0' + power % 10);
        power /= 10;
    } while (power != 0);
    while (count != 0) {
        *at++ = digits[--count];
    }
    *at = 0;
}

/* 有限の値の、16 進の指数の形 (0x1.8p+0)。非正規化数の先頭の数字は 0 で、0 の指数は 0。丸めは次の一桁だけを見て、8 より大きければ
 * 上げる。上げて先頭の数字が 2 になっても正規化しない。 */
static void to_hex(char *buffer, int precision, int caps, u64 bits) {
    int power = (int)(bits >> 52) & 0x7FF;
    u64 mantissa = bits & 0xFFFFFFFFFFFFFull;
    int zero = power == 0 && mantissa == 0;
    int kept = precision < 13 ? precision : 13;
    int at;
    if (power != 0) {
        mantissa |= 1ull << 52;
    }
    if (kept < 13) {
        int dropped = 4 * (13 - kept);
        int up = ((mantissa >> (dropped - 4)) & 0xF) > 8;
        mantissa = (mantissa >> dropped) + (up ? 1 : 0);
    }
    if ((bits >> 63) != 0) {
        *buffer++ = '-';
    }
    *buffer++ = '0';
    *buffer++ = caps ? 'X' : 'x';
    *buffer++ = (char)('0' + (int)(mantissa >> (4 * kept)));
    if (precision > 0) {
        *buffer++ = '.';
    }
    for (at = kept - 1; at >= 0; at--) {
        int digit = (int)(mantissa >> (4 * at)) & 0xF;
        *buffer++ = (char)(digit > 9 ? digit - 10 + (caps ? 'A' : 'a') : digit + '0');
    }
    memset(buffer, '0', (size_t)(precision - kept));
    add_power(buffer + (precision - kept), caps, zero ? 0 : power == 0 ? -1022 : power - 1023);
}

/* 有限でない値は、e の形 (1.#INF00e+000) の数字の部分の前に 0x を置き、指数を 0 にする。 */
static void to_hex_special(char *buffer, int precision, int caps, Decimal *decimal) {
    char *digits = buffer + (decimal->sign == '-');
    to_exponent(buffer, precision, caps, decimal, 0);
    shift_right(digits, 2);
    digits[0] = '0';
    digits[1] = caps ? 'X' : 'x';
    add_power(digits + 3 + (precision > 0 ? precision + 1 : 0), caps, 0);
}

/* 変換 kind (e E f g G a A) で value を buffer に書く。alternate は # の印。 */
void format_float(char *buffer, char kind, int precision, int alternate, double value) {
    Decimal decimal;
    int caps = kind == 'E' || kind == 'G' || kind == 'A';
    int asked = precision;
    int hexadecimal = kind == 'a' || kind == 'A';
    u64 bits;
    memcpy(&bits, &value, sizeof(bits));
    if (hexadecimal && ((bits >> 52) & 0x7FF) != 0x7FF) {
        to_hex(buffer, precision, caps, bits);
        if (alternate && asked == 0) {
            force_point(buffer);
        }
        return;
    }
    decompose(value, &decimal);
    buffer[0] = 0;
    if (hexadecimal) {
        to_hex_special(buffer, precision, caps, &decimal);
    } else if (kind == 'e' || kind == 'E') {
        to_exponent(buffer, precision, caps, &decimal, 0);
    } else if (kind == 'f') {
        to_fixed(buffer, precision, &decimal, 0);
    } else {
        int magnitude;
        char *digits = buffer + (decimal.sign == '-');
        if (precision == 0) {
            precision = 1;
        }
        round_digits(digits, precision, &decimal);
        magnitude = decimal.decpt - 1;
        if (magnitude < -4 || magnitude >= precision) {
            to_exponent(buffer, precision - 1, caps, &decimal, 1);
        } else {
            to_fixed(buffer, precision - decimal.decpt, &decimal, 1);
        }
        if (!alternate) {
            crop_zeros(buffer);
        }
    }
    /* 小数点を足すのは書式に書いた精度が 0 のとき (g の精度 0 を 1 と読んだ後でも)。 */
    if (alternate && asked == 0) {
        force_point(buffer);
    }
}
