#include "internal.h"

/* ---- 数の読み取り ("C" のロケール) -------------------------------------------------------- */

#define FLAG_UNSIGNED 1
#define FLAG_NEGATIVE 2
#define FLAG_OVERFLOW 4
#define FLAG_DIGIT 8

typedef unsigned long long u64;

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

static int letter(int c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}

/* Windows の msvcrt の strtol・strtoul・_strtoi64・_strtoui64 と同じ手順: 空白、符号、基数 0 なら接頭辞で基数を決め、16 なら
 * 0x を読み飛ばす。数字が一つも無ければ 0 で、終わりの位置は元の列の先頭。範囲を越えたら ERANGE で
 * 端の値にする (符号なしは幅の最大)。負の符号は最後に値を符号反転する (strtoul も)。 */
static u64 read_number(const char *text, char **end, int base, int flags, const Width *width) {
    const unsigned char *p = (const unsigned char *)text;
    u64 number = 0;
    unsigned int digit;
    int c;
    if (end != NULL) {
        *end = (char *)text;
    }
    if (text == NULL || !(base == 0 || (base >= 2 && base <= 36))) {
        set_errno(EINVAL);
        return 0;
    }
    c = *p++;
    while (isspace(c)) {
        c = *p++;
    }
    if (c == '-') {
        flags |= FLAG_NEGATIVE;
        c = *p++;
    } else if (c == '+') {
        c = *p++;
    }
    if (base == 0) {
        if (c != '0') {
            base = 10;
        } else if (*p == 'x' || *p == 'X') {
            base = 16;
        } else {
            base = 8;
        }
    }
    if (base == 16 && c == '0' && (*p == 'x' || *p == 'X')) {
        ++p;
        c = *p++;
    }
    for (;;) {
        if (c >= '0' && c <= '9') {
            digit = (unsigned int)(c - '0');
        } else if (letter(c)) {
            digit = (unsigned int)(toupper(c) - 'A' + 10);
        } else {
            break;
        }
        if (digit >= (unsigned int)base) {
            break;
        }
        flags |= FLAG_DIGIT;
        if (!append_digit(&number, (unsigned int)base, digit, width->unsigned_max)) {
            flags |= FLAG_OVERFLOW;
        }
        c = *p++;
    }
    --p;
    if (!(flags & FLAG_DIGIT)) {
        p = (const unsigned char *)text;
        number = 0;
    } else if ((flags & FLAG_OVERFLOW) ||
               (!(flags & FLAG_UNSIGNED) && (((flags & FLAG_NEGATIVE) && number > width->signed_max + 1u) ||
                                             (!(flags & FLAG_NEGATIVE) && number > width->signed_max)))) {
        set_errno(ERANGE);
        if (flags & FLAG_UNSIGNED) {
            number = width->unsigned_max;
        } else if (flags & FLAG_NEGATIVE) {
            number = width->signed_max + 1u;
        } else {
            number = width->signed_max;
        }
    }
    if (end != NULL) {
        *end = (char *)p;
    }
    if (flags & FLAG_NEGATIVE) {
        number = 0u - number;
    }
    return number;
}

long strtol(const char *text, char **end, int base) {
    return (long)read_number(text, end, base, 0, &WIDTH32);
}

unsigned long strtoul(const char *text, char **end, int base) {
    return (unsigned long)read_number(text, end, base, FLAG_UNSIGNED, &WIDTH32);
}

long long _strtoi64(const char *text, char **end, int base) {
    return (long long)read_number(text, end, base, 0, &WIDTH64);
}

unsigned long long _strtoui64(const char *text, char **end, int base) {
    return read_number(text, end, base, FLAG_UNSIGNED, &WIDTH64);
}

/* Windows の msvcrt の atoi・atol・_atoi64 は strtol を通らない: 空白と符号の後の数字を、範囲を
 * 見ずに (桁あふれは幅で回って) 足し、errno を変えない。 */
static u64 add_digits(const char *text) {
    const unsigned char *p = (const unsigned char *)text;
    u64 total = 0;
    int sign;
    int c;
    while (isspace(*p)) {
        ++p;
    }
    c = *p++;
    sign = c;
    if (c == '-' || c == '+') {
        c = *p++;
    }
    while (c >= '0' && c <= '9') {
        u64 low = (total & 0xFFFFFFFFull) * 10u + (unsigned int)(c - '0');
        u64 high = (total >> 32) * 10u + (low >> 32);
        total = (high << 32) | (low & 0xFFFFFFFFull);
        c = *p++;
    }
    return sign == '-' ? 0u - total : total;
}

int atoi(const char *text) {
    return (int)add_digits(text);
}

long atol(const char *text) {
    return (long)add_digits(text);
}

long long _atoi64(const char *text) {
    return (long long)add_digits(text);
}
