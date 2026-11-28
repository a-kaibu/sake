#include "internal.h"

/* ---- 数の読み取り ("C" のロケール) -------------------------------------------------------- */

#define FLAG_UNSIGNED 1
#define FLAG_NEGATIVE 2
#define FLAG_OVERFLOW 4
#define FLAG_DIGIT 8

#define LONG_MAX 0x7FFFFFFFul
#define LONG_MIN_MAGNITUDE 0x80000000ul
#define ULONG_MAX 0xFFFFFFFFul

static int letter(int c) {
    return (c >= 'a' && c <= 'z') || (c >= 'A' && c <= 'Z');
}

/* Windows の msvcrt の strtol・strtoul と同じ手順: 空白、符号、基数 0 なら接頭辞で基数を決め、16 なら
 * 0x を読み飛ばす。数字が一つも無ければ 0 で、終わりの位置は元の列の先頭。範囲を越えたら ERANGE で
 * 端の値にする (strtoul は ULONG_MAX)。負の符号は最後に値を符号反転する (strtoul も)。 */
static unsigned long read_number(const char *text, char **end, int base, int flags) {
    const unsigned char *p = (const unsigned char *)text;
    unsigned long number = 0;
    unsigned long most;
    unsigned long last_digit;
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
    most = ULONG_MAX / (unsigned long)base;
    last_digit = ULONG_MAX % (unsigned long)base;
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
        if (number < most || (number == most && digit <= last_digit)) {
            number = number * (unsigned long)base + digit;
        } else {
            flags |= FLAG_OVERFLOW;
        }
        c = *p++;
    }
    --p;
    if (!(flags & FLAG_DIGIT)) {
        p = (const unsigned char *)text;
        number = 0;
    } else if ((flags & FLAG_OVERFLOW) ||
               (!(flags & FLAG_UNSIGNED) && (((flags & FLAG_NEGATIVE) && number > LONG_MIN_MAGNITUDE) ||
                                             (!(flags & FLAG_NEGATIVE) && number > LONG_MAX)))) {
        set_errno(ERANGE);
        if (flags & FLAG_UNSIGNED) {
            number = ULONG_MAX;
        } else if (flags & FLAG_NEGATIVE) {
            number = LONG_MIN_MAGNITUDE;
        } else {
            number = LONG_MAX;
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
    return (long)read_number(text, end, base, 0);
}

unsigned long strtoul(const char *text, char **end, int base) {
    return read_number(text, end, base, FLAG_UNSIGNED);
}

int atoi(const char *text) {
    return (int)read_number(text, NULL, 10, 0);
}

long atol(const char *text) {
    return (long)read_number(text, NULL, 10, 0);
}
