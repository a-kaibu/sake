#include "internal.h"

/* ---- メモリと文字列 ------------------------------------------------------------------------ */

void *memcpy(void *to, const void *from, size_t n) {
    unsigned char *d = (unsigned char *)to;
    const unsigned char *s = (const unsigned char *)from;
    while (n-- != 0) {
        *d++ = *s++;
    }
    return to;
}

void *memmove(void *to, const void *from, size_t n) {
    unsigned char *d = (unsigned char *)to;
    const unsigned char *s = (const unsigned char *)from;
    /* 書き先が元の中から始まるときだけ、後ろから写す。 */
    if ((size_t)d - (size_t)s >= n) {
        while (n-- != 0) {
            *d++ = *s++;
        }
    } else {
        d += n;
        s += n;
        while (n-- != 0) {
            *--d = *--s;
        }
    }
    return to;
}

/* 入らなければ to の size バイトを 0 で埋めて断る。数が 0 なら他の引数を見ない。 */
int memcpy_s(void *to, size_t size, const void *from, size_t count) {
    if (count == 0) {
        return 0;
    }
    if (to == NULL) {
        invalid_parameter();
        return EINVAL;
    }
    if (from == NULL || size < count) {
        int error = from == NULL ? EINVAL : ERANGE;
        memset(to, 0, size);
        refuse(error);
        return error;
    }
    memcpy(to, from, count);
    return 0;
}

/* 入らなければ何も書かずに断る。 */
int memmove_s(void *to, size_t size, const void *from, size_t count) {
    if (count == 0) {
        return 0;
    }
    if (to == NULL || from == NULL || size < count) {
        int error = to == NULL || from == NULL ? EINVAL : ERANGE;
        refuse(error);
        return error;
    }
    memmove(to, from, count);
    return 0;
}

void *memset(void *to, int value, size_t n) {
    unsigned char *d = (unsigned char *)to;
    while (n-- != 0) {
        *d++ = (unsigned char)value;
    }
    return to;
}

int memcmp(const void *a, const void *b, size_t n) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    for (; n != 0; n--, x++, y++) {
        if (*x != *y) {
            return *x < *y ? -1 : 1;
        }
    }
    return 0;
}

void *memchr(const void *p, int value, size_t n) {
    const unsigned char *s = (const unsigned char *)p;
    for (; n != 0; n--, s++) {
        if (*s == (unsigned char)value) {
            return (void *)s;
        }
    }
    return NULL;
}

/* ---- 0 で終わる文字列 ---------------------------------------------------------------------- */

/* 大文字と小文字を区別しない比較を、引数の誤りで行わなかった答え (msvcrt の _NLSCMPERROR)。 */
#define NOT_COMPARED 0x7FFFFFFF

/* バイトの比較は大小だけ、16 ビットの単位の比較は差を答える。 */
#define SIGN_OF(x, y) ((x) == (y) ? 0 : ((x) < (y) ? -1 : 1))
#define DIFFERENCE(x, y) ((x) - (y))

#include "bytes.h"
#include "text.h"
#include "unnamed.h"

#include "units.h"
#include "text.h"
#include "unnamed.h"

int _strcmpi(const char *a, const char *b) {
    return _stricmp(a, b);
}

/* 引数は数が 0 でも確かめ、0x7FFFFFFF を越える数も誤りとする。 */
int _strnicmp(const char *a, const char *b, size_t n) {
    if (a == NULL || b == NULL || n > 0x7FFFFFFFu) {
        invalid_parameter();
        return NOT_COMPARED;
    }
    return compare_bytes(a, b, n);
}

/* 数が 0 なら引数を見ない。数の上限は無い。 */
int _wcsnicmp(const WCHAR *a, const WCHAR *b, size_t n) {
    if (n == 0) {
        return 0;
    }
    if (a == NULL || b == NULL) {
        invalid_parameter();
        return NOT_COMPARED;
    }
    return compare_units(a, b, n);
}

/* 終わりの 0 で止まらず n バイトを、ASCII の大文字と小文字を区別せずに比べる。数が 0 なら引数を見ない。 */
int _memicmp(const void *a, const void *b, size_t n) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    if (n == 0) {
        return 0;
    }
    if (a == NULL || b == NULL) {
        invalid_parameter();
        return NOT_COMPARED;
    }
    for (; n != 0; n--, x++, y++) {
        if (tolower(*x) != tolower(*y)) {
            return SIGN_OF(tolower(*x), tolower(*y));
        }
    }
    return 0;
}

void c_locale_only(const char *function, const void *locale) {
    if (locale != NULL) {
        CrtUnsupported(function, "NULL でないロケール");
    }
}

int _memicmp_l(const void *a, const void *b, size_t n, const void *locale) {
    c_locale_only("_memicmp_l", locale);
    return _memicmp(a, b, n);
}

char *_strrev(char *text) {
    char *left = text;
    char *right = text + strlen(text);
    while (left < right) {
        char last = *--right;
        *right = *left;
        *left++ = last;
    }
    return text;
}

size_t __strncnt(const char *text, size_t most) {
    return strnlen(text, most);
}
