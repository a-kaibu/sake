#include "internal.h"

/* ---- 数を文字の列にする (_ecvt・_fcvt・_gcvt と _s) ------------------------------------------------
 * printf と同じく、有効数字 17 桁の列 (float.c の decompose) を求める桁で四捨五入する。 */

/* 返す列の長さの上限 (msvcrt の _CVTBUFSIZE は 349 で、_fptostr は桁の数より 2 大きい器を求める)。 */
#define MOST_DIGITS 347

/* value を digits 桁 (負は 0 桁) にして text (MOST_DIGITS + 2 バイト以上) に書く。after_point なら digits は小数点より下の桁数。
 * 小数点の位置と符号を返す。 */
static void convert_digits(char *text, double value, int digits, int after_point, int *decpt, int *sign) {
    Decimal decimal;
    decompose(value, &decimal);
    if (after_point) {
        digits = digits > MOST_DIGITS ? MOST_DIGITS : digits;
        digits += decimal.decpt;
    }
    if (digits > MOST_DIGITS) {
        digits = MOST_DIGITS;
    }
    if (digits < 0) {
        text[0] = 0;
    } else {
        round_digits(text, digits, &decimal);
    }
    *decpt = decimal.decpt;
    *sign = decimal.sign == '-';
}

/* 繰り上がると列は一桁長くなるので、_ecvt は count 桁に切る。負の count は四捨五入しない。 */
static void significant(char *text, double value, int count, int *decpt, int *sign) {
    size_t kept = count < 0 ? 0 : count > MOST_DIGITS ? MOST_DIGITS : (size_t)count;
    convert_digits(text, value, count, 0, decpt, sign);
    if (strlen(text) > kept) {
        text[kept] = 0;
    }
}

char *_ecvt(double value, int count, int *decpt, int *sign) {
    char *text = thread_data()->cvt;
    significant(text, value, count, decpt, sign);
    return text;
}

char *_fcvt(double value, int places, int *decpt, int *sign) {
    char *text = thread_data()->cvt;
    convert_digits(text, value, places, 1, decpt, sign);
    return text;
}

/* 有効数字 precision 桁の短い形。丸める前の指数が -1 より小さいか precision - 1 より大きければ指数の形。後ろの 0 は落とし、
 * 小数点より下に書ける桁が無いとき (指数の形では precision が 1) だけ小数点を書かない。 */
static void general(char *out, double value, int precision) {
    char digits[MOST_DIGITS + 2];
    Decimal decimal;
    int unrounded;
    int exponential;
    int decpt;
    int length;
    int sign;
    int i;
    decompose(value, &decimal);
    unrounded = decimal.decpt;
    exponential = value != 0 && (unrounded < 0 || unrounded > precision);
    round_digits(digits, precision, &decimal);
    decpt = decimal.decpt;
    sign = decimal.sign == '-';
    length = (int)strlen(digits);
    while (length > 1 && digits[length - 1] == '0') {
        length--;
    }
    if (sign) {
        *out++ = '-';
    }
    if (value == 0) {
        *out++ = '0';
        *out++ = '.';
    } else if (exponential) {
        int power = decpt - 1;
        *out++ = digits[0];
        if (precision > 1) {
            *out++ = '.';
        }
        for (i = 1; i < length; i++) {
            *out++ = digits[i];
        }
        *out++ = 'e';
        *out++ = power < 0 ? '-' : '+';
        power = power < 0 ? -power : power;
        *out++ = (char)('0' + power / 100);
        *out++ = (char)('0' + power / 10 % 10);
        *out++ = (char)('0' + power % 10);
    } else if (decpt <= 0) {
        *out++ = '0';
        *out++ = '.';
        for (i = decpt; i < 0; i++) {
            *out++ = '0';
        }
        for (i = 0; i < length; i++) {
            *out++ = digits[i];
        }
    } else {
        for (i = 0; i < decpt; i++) {
            *out++ = i < length ? digits[i] : '0';
        }
        if (precision != unrounded) {
            *out++ = '.';
        }
        for (; i < length; i++) {
            *out++ = digits[i];
        }
    }
    *out = 0;
}

static int clamped(int precision) {
    return precision < 1 ? 1 : precision > MOST_DIGITS ? MOST_DIGITS : precision;
}

char *_gcvt(double value, int precision, char *out) {
    if (out == NULL) {
        invalid_parameter();
        return NULL;
    }
    general(out, value, clamped(precision));
    return out;
}

/* ---- 大きさを調べる形 ---- */

/* text を to (size バイト) に写す。入らなければ空にして ERANGE。 */
static int deliver(char *to, size_t size, const char *text) {
    size_t length = strlen(text) + 1;
    if (length > size) {
        to[0] = 0;
        refuse(ERANGE);
        return ERANGE;
    }
    memcpy(to, text, length);
    return 0;
}

/* 器は桁の数より 2 大きくなければ ERANGE で、そのとき decpt と sign は変えない。 */
static int digits_checked(char *to, size_t size, double value, int count, int after_point, int *decpt, int *sign) {
    char text[MOST_DIGITS + 2];
    int point;
    int negative;
    int asked;
    if (to == NULL || size == 0 || decpt == NULL || sign == NULL) {
        refuse(EINVAL);
        return EINVAL;
    }
    to[0] = 0;
    if (after_point) {
        convert_digits(text, value, count, 1, &point, &negative);
        asked = (int)strlen(text);
    } else {
        significant(text, value, count, &point, &negative);
        asked = count < 0 ? 0 : count;
    }
    if ((size_t)asked + 2 > size) {
        refuse(ERANGE);
        return ERANGE;
    }
    *decpt = point;
    *sign = negative;
    return deliver(to, size, text);
}

int _ecvt_s(char *to, size_t size, double value, int count, int *decpt, int *sign) {
    return digits_checked(to, size, value, count, 0, decpt, sign);
}

int _fcvt_s(char *to, size_t size, double value, int places, int *decpt, int *sign) {
    return digits_checked(to, size, value, places, 1, decpt, sign);
}

int _gcvt_s(char *to, size_t size, double value, int precision) {
    char text[MOST_DIGITS + 16];
    if (to == NULL || size == 0) {
        refuse(EINVAL);
        return EINVAL;
    }
    general(text, value, clamped(precision));
    return deliver(to, size, text);
}
