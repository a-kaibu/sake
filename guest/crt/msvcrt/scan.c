#include "internal.h"

/* ---- 文字から浮動小数点数 (atof) ------------------------------------------------------------ */

/* Windows の msvcrt の atof と同じ手順 (__strgtold12・__multtenpow12・__ld12mul・_ld12tod):
 *
 * - 空白、符号、小数点を含む数字の列、指数 (e・E・d・D の後に符号と数字) を読む。有効数字は先頭の
 *   24 桁だけを使い (guest/atof.golden の w の行、24 桁の整数は 80 ビットに収まる)、それより先の整数の桁は位置だけを数える。
 * - 24 桁の整数を 80 ビットの仮数 (最上位のビットが 1) にし、10 の指数が 0 でなければ仮数の下の
 *   16 ビットを捨て、指数の 8 進数の桁ごとに 10 の冪の表 (正確な値を 80 ビットで切り捨てたもの) を
 *   掛ける。掛け算は 16 ビットの語の積のうち上の方だけを足し (下の語の積は捨てる)、上の 96 ビットを
 *   80 ビットへ最も近い偶数に丸める。
 * - 80 ビットの値を double の 53 ビットへ丸める: 捨てる最初のビットが 1 で、その先に 1 があるときだけ
 *   繰り上げる (ちょうど中は切り捨て)。非正規化数は先に右へずらし、96 ビットの外へ出たビットは捨てる。 */

#define MANTISSA_DIGITS 24

/* 80 ビットの仮数 (w[0] が下の語、w[4] の最上位のビットが 1) と指数: 値は 仮数 * 2^(e - 80)。 */
typedef struct {
    unsigned short w[5];
    int e;
} Ld12;

/* 10^(d * 8^g) と 10^-(d * 8^g) (d は 1 から 7、g は 0 から 2)。 */
static const Ld12 powers_up[3][7] = {
    {{{0x0000, 0x0000, 0x0000, 0x0000, 0xA000}, 4}, {{0x0000, 0x0000, 0x0000, 0x0000, 0xC800}, 7}, {{0x0000, 0x0000, 0x0000, 0x0000, 0xFA00}, 10}, {{0x0000, 0x0000, 0x0000, 0x0000, 0x9C40}, 14}, {{0x0000, 0x0000, 0x0000, 0x0000, 0xC350}, 17}, {{0x0000, 0x0000, 0x0000, 0x0000, 0xF424}, 20}, {{0x0000, 0x0000, 0x0000, 0x8000, 0x9896}, 24}},
    {{{0x0000, 0x0000, 0x0000, 0x2000, 0xBEBC}, 27}, {{0x0000, 0x0000, 0x0400, 0xC9BF, 0x8E1B}, 54}, {{0x0000, 0xA100, 0xCCED, 0x1BCE, 0xD3C2}, 80}, {{0xF020, 0xB59D, 0x2B70, 0xADA8, 0x9DC5}, 107}, {{0x5DCF, 0x25FD, 0x1AE5, 0x4F8E, 0xEB19}, 133}, {{0x9670, 0x95D6, 0x0E43, 0x8D05, 0xAF29}, 160}, {{0xBFF8, 0x449F, 0x81ED, 0x8F12, 0x8281}, 187}},
    {{{0x3CBF, 0xA6D5, 0xFFCF, 0x1F49, 0xC278}, 213}, {{0xC66F, 0x8CDF, 0x80E9, 0x47C9, 0x93BA}, 426}, {{0x85BB, 0x556A, 0x3927, 0xF78D, 0xE070}, 638}, {{0xDDBB, 0xDE8D, 0x9DF9, 0xEBFB, 0xAA7E}, 851}, {{0xE6A1, 0xE375, 0xF2CC, 0x2F29, 0x8184}, 1064}, {{0x1027, 0xAA17, 0xAEF8, 0xE310, 0xC4C5}, 1276}, {{0xA7EA, 0xF3D3, 0xEBF7, 0x4AE1, 0x957A}, 1489}},
};
static const Ld12 powers_down[3][7] = {
    {{{0xCCCC, 0xCCCC, 0xCCCC, 0xCCCC, 0xCCCC}, -3}, {{0x3D70, 0xD70A, 0x70A3, 0x0A3D, 0xA3D7}, -6}, {{0x645A, 0xDF3B, 0x8D4F, 0x6E97, 0x8312}, -9}, {{0xD3C3, 0x652B, 0xE219, 0x1758, 0xD1B7}, -13}, {{0x0FCF, 0x8423, 0x1B47, 0xAC47, 0xA7C5}, -16}, {{0xA63F, 0x69B5, 0xAF6C, 0xBD05, 0x8637}, -19}, {{0x3D32, 0x42BC, 0xE57A, 0x94D5, 0xD6BF}, -23}},
    {{{0xFDC2, 0xCEFC, 0x8461, 0x7711, 0xABCC}, -26}, {{0x4C2E, 0xE15B, 0xC44D, 0x94BE, 0xE695}, -53}, {{0xC492, 0x3B52, 0x4475, 0x14CD, 0x9ABE}, -79}, {{0x67DE, 0x94BA, 0x4539, 0x1EAD, 0xCFB1}, -106}, {{0x2323, 0xE2C6, 0xBABC, 0x313B, 0x8B61}, -132}, {{0x5560, 0xC159, 0xB17E, 0x7C53, 0xBB12}, -159}, {{0xEED6, 0x8D2E, 0xBE06, 0x8592, 0xFB15}, -186}},
    {{{0x3F23, 0xE9A5, 0xA539, 0xEA27, 0xA87F}, -212}, {{0xAC7C, 0xE4A0, 0x64BC, 0x467C, 0xDDD0}, -425}, {{0x7B63, 0xCC06, 0x5423, 0x8377, 0x91FF}, -637}, {{0xFA91, 0x1939, 0x637A, 0x4325, 0xC031}, -850}, {{0x8920, 0x38D0, 0x4782, 0xB897, 0xFD00}, -1063}, {{0x88DB, 0x0857, 0xB11B, 0xE3E8, 0xA686}, -1275}, {{0x84C6, 0x4244, 0xB607, 0x7599, 0xDB37}, -1488}},
};

/* x に y を掛ける (msvcrt の __ld12mul)。 */
static void ld12_multiply(Ld12 *x, const Ld12 *y) {
    unsigned short t[7] = {0, 0, 0, 0, 0, 0, 0};
    int i;
    int j;
    int k;
    int e = x->e + y->e;
    int round_up;
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 5 - i; j++) {
            unsigned int product = (unsigned int)x->w[i + j] * y->w[4 - j];
            unsigned int sum = ((unsigned int)t[i] | (unsigned int)t[i + 1] << 16) + product;
            t[i] = (unsigned short)sum;
            t[i + 1] = (unsigned short)(sum >> 16);
            if (sum < product) {
                t[i + 2]++;
            }
        }
    }
    /* 最上位のビットが 1 になるまで左へずらす。 */
    while ((t[5] & 0x8000u) == 0) {
        for (k = 5; k > 0; k--) {
            t[k] = (unsigned short)(t[k] << 1 | t[k - 1] >> 15);
        }
        t[0] = (unsigned short)(t[0] << 1);
        e--;
    }
    round_up = t[0] > 0x8000u || (t[0] == 0x8000u && (t[1] & 1u) != 0);
    for (k = 0; k < 5; k++) {
        x->w[k] = t[k + 1];
    }
    if (round_up) {
        for (k = 0; k < 5; k++) {
            if (++x->w[k] != 0) {
                break;
            }
        }
        if (k == 5) {
            x->w[4] = 0x8000u;
            e++;
        }
    }
    x->e = e;
}

/* x に 10^power を掛ける (msvcrt の __multtenpow12)。 */
static void multiply_power_of_ten(Ld12 *x, int power) {
    const Ld12(*table)[7] = powers_up;
    int group = 0;
    if (power == 0) {
        return;
    }
    if (power < 0) {
        power = -power;
        table = powers_down;
    }
    x->w[0] = 0;
    while (power != 0) {
        int digit = power & 7;
        power >>= 3;
        if (digit != 0) {
            ld12_multiply(x, &table[group][digit - 1]);
        }
        group++;
    }
}

/* 96 ビット (m[0] が上の語) を n ビット右へずらす (外へ出たビットは捨てる)。 */
static void shift_right_96(unsigned int *m, int n) {
    while (n >= 32) {
        m[2] = m[1];
        m[1] = m[0];
        m[0] = 0;
        n -= 32;
    }
    if (n > 0) {
        m[2] = m[2] >> n | m[1] << (32 - n);
        m[1] = m[1] >> n | m[0] << (32 - n);
        m[0] >>= n;
    }
}

/* 80 ビットの値を、仮数が隠れた 1 を含めて precision ビット、指数の欄が exponent_bits ビットの形の bits にする (符号を除く。
 * msvcrt の _ld12cvt。double は 53 と 11、float は 24 と 8)。 */
static unsigned long long ld12_round(const Ld12 *x, int precision, int exponent_bits) {
    unsigned int m[3];
    unsigned long long keep;
    int bias = (1 << (exponent_bits - 1)) - 1;
    int largest = (1 << exponent_bits) - 1;
    int exponent = x->e + bias - 1;
    unsigned long long wide;
    int discard = 64 - precision;
    m[0] = (unsigned int)x->w[4] << 16 | x->w[3];
    m[1] = (unsigned int)x->w[2] << 16 | x->w[1];
    m[2] = (unsigned int)x->w[0] << 16;
    if (exponent < 1) {
        if (1 - exponent >= 96) {
            return 0;
        }
        shift_right_96(m, 1 - exponent);
    }
    /* 上の precision ビットを残し、捨てる最初のビットが 1 でその先に 1 があれば繰り上げる。 */
    wide = (unsigned long long)m[0] << 32 | m[1];
    keep = wide >> discard;
    if ((wide >> (discard - 1) & 1u) != 0 && ((wide & ((1ull << (discard - 1)) - 1u)) != 0 || m[2] != 0)) {
        keep++;
    }
    if (exponent < 1) {
        /* 非正規化数 (繰り上がれば最も小さい正規化数)。 */
        return keep;
    }
    if ((keep >> precision) != 0) {
        keep >>= 1;
        exponent++;
    }
    if (exponent >= largest) {
        return (unsigned long long)largest << (precision - 1);
    }
    /* keep は隠れた 1 を含むので、指数の欄には exponent - 1 を置く。 */
    return ((unsigned long long)(exponent - 1) << (precision - 1)) + keep;
}

/* digits (1 から 24 桁) * 10^power を、ld12_round と同じ形の bits にする (符号を除く)。 */
static unsigned long long scale_decimal(const char *digits, int count, int power, int precision, int exponent_bits) {
    Ld12 x;
    int i;
    int k;
    if (count + power > 310) {
        return (unsigned long long)((1 << exponent_bits) - 1) << (precision - 1);
    }
    if (count + power < -330) {
        return 0;
    }
    /* 24 桁の整数 (2^80 より小さい) を 80 ビットの仮数にする (msvcrt の __mtold12)。 */
    memset(&x, 0, sizeof(x));
    for (i = 0; i < count; i++) {
        unsigned int carry = (unsigned int)(digits[i] - '0');
        for (k = 0; k < 5; k++) {
            unsigned int part = (unsigned int)x.w[k] * 10u + carry;
            x.w[k] = (unsigned short)part;
            carry = part >> 16;
        }
    }
    x.e = 80;
    while ((x.w[4] & 0x8000u) == 0) {
        for (k = 4; k > 0; k--) {
            x.w[k] = (unsigned short)(x.w[k] << 1 | x.w[k - 1] >> 15);
        }
        x.w[0] = (unsigned short)(x.w[0] << 1);
        x.e--;
    }
    multiply_power_of_ten(&x, power);
    return ld12_round(&x, precision, exponent_bits);
}

/* 10 進の浮動小数点数の列を読んだもの: 値は digits (count 桁) * 10^power。seen は数字があったか、end は読み終えた位置
 * (数字が無ければ列の先頭)。 */
typedef struct {
    char digits[MANTISSA_DIGITS];
    int count;
    int power;
    int negative;
    int seen;
    const unsigned char *end;
} ScannedNumber;

/* 浮動小数点数の列を読む。
 * 数字が一つも無ければ変換は無かったことにし、終わりは列の先頭。指数の数字が無ければ
 * 指数は読みに入れない (終わりは e・E・d・D の前)。 */
static ScannedNumber read_decimal(const char *text) {
    ScannedNumber read;
    char *digits = read.digits;
    int count = 0;
    int power = 0;
    int negative = 0;
    int seen = 0;
    const unsigned char *p = (const unsigned char *)text;
    const unsigned char *end;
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
    end = p;
    if (seen && (*p == 'e' || *p == 'E' || *p == 'd' || *p == 'D')) {
        int exponent = 0;
        int exponent_negative = 0;
        const unsigned char *q = p + 1;
        int exponent_digits = 0;
        if (*q == '+' || *q == '-') {
            exponent_negative = *q == '-';
            q++;
        }
        for (; *q >= '0' && *q <= '9'; q++) {
            exponent_digits = 1;
            if (exponent < 100000) {
                exponent = exponent * 10 + (*q - '0');
            }
        }
        if (exponent_digits) {
            power += exponent_negative ? -exponent : exponent;
            end = q;
        }
    }
    read.count = count;
    read.power = power;
    read.negative = negative;
    read.seen = seen;
    read.end = seen ? end : (const unsigned char *)text;
    return read;
}

static double read_float(const char *text, const unsigned char **endpos, int *range_error) {
    ScannedNumber read = read_decimal(text);
    unsigned long long bits;
    double value;
    if (range_error != NULL) {
        *range_error = 0;
    }
    if (endpos != NULL) {
        *endpos = read.end;
    }
    if (!read.seen) {
        /* 数字の無い列は、符号を付けない 0。 */
        return 0.0;
    }
    bits = read.count == 0 ? 0 : scale_decimal(read.digits, read.count, read.power, 53, 11);
    if (read.negative) {
        bits |= 0x8000000000000000ull;
    }
    /* strtod は、無限大になるあふれと 0 になる消える値で ERANGE (atof も同じ仕組みだが、
     * errno は呼ぶ側が確かめるだけ)。 */
    if (range_error != NULL && read.count != 0 &&
        ((bits & 0x7FF0000000000000ull) == 0x7FF0000000000000ull || (bits & 0x7FFFFFFFFFFFFFFFull) == 0)) {
        *range_error = 1;
    }
    memcpy(&value, &bits, sizeof(value));
    return value;
}

double atof(const char *text) {
    if (text == NULL) {
        invalid_parameter();
        return 0.0;
    }
    return read_float(text, NULL, NULL);
}

double strtod(const char *text, char **end) {
    const unsigned char *endpos = NULL;
    int range_error = 0;
    double value;
    if (text == NULL) {
        if (end != NULL) {
            *end = NULL;
        }
        invalid_parameter();
        return 0.0;
    }
    /* msvcrt の strtod は、成功でも errno を 0 にする (atof は変えない)。 */
    set_errno(0);
    value = read_float(text, end != NULL ? &endpos : NULL, &range_error);
    if (end != NULL) {
        *end = (char *)endpos;
    }
    if (range_error) {
        set_errno(ERANGE);
    }
    return value;
}

double _strtod_l(const char *text, char **end, const void *locale) {
    c_locale_only("_strtod_l", locale);
    return strtod(text, end);
}
