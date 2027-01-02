#include "internal.h"

/* ---- 多バイトの文字列の比べ・写し・大文字小文字 ------------------------------------------------ */

typedef unsigned char mbchar;

#define COMPARE_ERROR 0x7FFFFFFF

/* 大文字を小文字にした文字の値。932 は全角の英字も変える。 */
static unsigned int mb_lower(unsigned int c) {
    if (c < 0x100) {
        return c >= 'A' && c <= 'Z' ? c + ('a' - 'A') : c;
    }
    return _getmbcp() == 932 && c >= 0x8260 && c <= 0x8279 ? c + 0x21 : c;
}

static unsigned int mb_upper(unsigned int c) {
    if (c < 0x100) {
        return c >= 'a' && c <= 'z' ? c - ('a' - 'A') : c;
    }
    return _getmbcp() == 932 && c >= 0x8281 && c <= 0x829A ? c - 0x21 : c;
}

/* 一バイトだけのコードページでの戻り値は、実機の版で違う。32 ビット版の _mbsncmp と _mbsnbcmp は strncmp の差、x64 版の
 * 大文字小文字を無視する比べは小文字にした字の差。ほかは -1・0・1。 */
#ifdef _WIN64
#define COUNTED_IS_STRNCMP 0
#define FOLDED_IS_DIFFERENCE 1
#else
#define COUNTED_IS_STRNCMP 1
#define FOLDED_IS_DIFFERENCE 0
#endif

/* 文字を順に比べる。比べる長さは chars 文字と bytes バイトのどちらか先に尽きる方まで。 */
static int compare(const mbchar *a, const mbchar *b, size_t chars, size_t bytes, int fold) {
    size_t a_width;
    size_t b_width;
    unsigned int x;
    unsigned int y;
    if (a == NULL || b == NULL) {
        invalid_parameter();
        return COMPARE_ERROR;
    }
    while (chars != 0 && bytes != 0) {
        x = mb_read(a, &a_width);
        y = mb_read(b, &b_width);
        /* 残りのバイトに入らない二バイトの文字は、終わりと同じ。 */
        if (a_width > bytes) {
            x = 0;
        }
        if (b_width > bytes) {
            y = 0;
        }
        if (fold) {
            x = mb_lower(x);
            y = mb_lower(y);
        }
        if (x != y) {
            if (FOLDED_IS_DIFFERENCE && fold && _getmbcp() == 0) {
                return (int)x - (int)y;
            }
            return x < y ? -1 : 1;
        }
        if (x == 0) {
            break;
        }
        a += a_width;
        b += b_width;
        chars--;
        bytes -= bytes == (size_t)-1 ? 0 : a_width;
    }
    return 0;
}

int _mbscmp(const mbchar *a, const mbchar *b) {
    return compare(a, b, (size_t)-1, (size_t)-1, 0);
}

int _mbsicmp(const mbchar *a, const mbchar *b) {
    return compare(a, b, (size_t)-1, (size_t)-1, 1);
}

/* 大文字小文字を分ける、数を限った比べ。 */
static int counted(const mbchar *a, const mbchar *b, size_t chars, size_t bytes) {
    if (COUNTED_IS_STRNCMP && _getmbcp() == 0 && a != NULL && b != NULL) {
        return strncmp((const char *)a, (const char *)b, chars < bytes ? chars : bytes);
    }
    return compare(a, b, chars, bytes, 0);
}

int _mbsncmp(const mbchar *a, const mbchar *b, size_t count) {
    return count == 0 ? 0 : counted(a, b, count, (size_t)-1);
}

int _mbsnicmp(const mbchar *a, const mbchar *b, size_t count) {
    return count == 0 ? 0 : compare(a, b, count, (size_t)-1, 1);
}

int _mbsnbcmp(const mbchar *a, const mbchar *b, size_t bytes) {
    return bytes == 0 ? 0 : counted(a, b, (size_t)-1, bytes);
}

int _mbsnbicmp(const mbchar *a, const mbchar *b, size_t bytes) {
    return bytes == 0 ? 0 : compare(a, b, (size_t)-1, bytes, 1);
}

/* ---- 写す・つなぐ ---- */

mbchar *_mbscpy(mbchar *to, const mbchar *from) {
    memcpy(to, from, strlen((const char *)from) + 1);
    return to;
}

mbchar *_mbscat(mbchar *to, const mbchar *from) {
    _mbscpy(to + strlen((const char *)to), from);
    return to;
}

/* from を out へ count 文字 (by_bytes なら count バイト) まで写し、書いた末尾を返して、残りの数を left に置く。終わりの 0 も
 * 写す。半分になる二バイトの文字 (バイトが足りないか、後ろが 0) は、そのバイトを 0 にして終わる。 */
static mbchar *copy_run(mbchar *out, const mbchar *from, size_t count, int by_bytes, size_t *left) {
    while (count != 0) {
        count--;
        if (_ismbblead(*from)) {
            if (by_bytes) {
                if (count == 0) {
                    *out++ = 0;
                    break;
                }
                count--;
            }
            if (from[1] == 0) {
                *out++ = 0;
                *out++ = 0;
                break;
            }
            *out++ = *from++;
            *out++ = *from++;
        } else if ((*out++ = *from++) == 0) {
            break;
        }
    }
    *left = count;
    return out;
}

/* 写した後、残りの数だけ 0 を書く。 */
mbchar *_mbsncpy(mbchar *to, const mbchar *from, size_t count) {
    size_t left;
    mbchar *end = copy_run(to, from, count, 0, &left);
    memset(end, 0, left);
    return to;
}

mbchar *_mbsnbcpy(mbchar *to, const mbchar *from, size_t count) {
    size_t left;
    mbchar *end = copy_run(to, from, count, 1, &left);
    memset(end, 0, left);
    return to;
}

/* つないだ後ろには、写した 0 があっても、もう一つ 0 を書く。 */
static mbchar *append(mbchar *to, const mbchar *from, size_t count, int by_bytes) {
    size_t left;
    if (_getmbcp() == 0) {
        strncat((char *)to, (const char *)from, count);
    } else {
        *copy_run(to + strlen((const char *)to), from, count, by_bytes, &left) = 0;
    }
    return to;
}

mbchar *_mbsncat(mbchar *to, const mbchar *from, size_t count) {
    return append(to, from, count, 0);
}

mbchar *_mbsnbcat(mbchar *to, const mbchar *from, size_t count) {
    return append(to, from, count, 1);
}

mbchar *_mbsdup(const mbchar *s) {
    size_t length;
    mbchar *copy;
    if (s == NULL) {
        return NULL;
    }
    length = strlen((const char *)s) + 1;
    copy = (mbchar *)malloc(length);
    if (copy != NULL) {
        memcpy(copy, s, length);
    }
    return copy;
}

/* ---- 置き換える ---- */

static void write_char(mbchar *at, unsigned int c, size_t width) {
    if (width == 2) {
        at[0] = (mbchar)(c >> 8);
        at[1] = (mbchar)c;
    } else {
        at[0] = (mbchar)c;
    }
}

static mbchar *recase(mbchar *s, unsigned int (*change)(unsigned int)) {
    mbchar *at = s;
    size_t width;
    unsigned int c;
    if (s == NULL) {
        invalid_parameter();
        return NULL;
    }
    for (; (c = mb_read(at, &width)) != 0; at += width) {
        write_char(at, change(c), width);
    }
    return s;
}

mbchar *_mbsupr(mbchar *s) {
    return recase(s, mb_upper);
}

mbchar *_mbslwr(mbchar *s) {
    return recase(s, mb_lower);
}

/* 先頭から chars 文字 (limit が限られていれば limit バイト) を c にする。二バイトの c が入りきらないバイトは空白にする。
 * 文字を途中で切る書き方で残るバイトも空白にする (バイトで数えて一バイトの c を書くときは残す)。 */
static mbchar *fill(mbchar *s, unsigned int c, size_t chars, size_t limit) {
    mbchar *at = s;
    size_t width;
    if (_getmbcp() == 0) {
        c &= 0xFF;
    }
    width = c > 0xFF ? 2 : 1;
    while (chars-- != 0 && limit != 0 && *at != 0) {
        if (width == 2) {
            if (at[1] == 0 || limit < 2) {
                *at = ' ';
                break;
            }
            if (!_ismbblead(at[0]) && _ismbblead(at[1]) && at[2] != 0) {
                at[2] = ' ';
            }
        } else if (limit == (size_t)-1 && _ismbblead(*at) && at[1] != 0) {
            at[1] = ' ';
        }
        write_char(at, c, width);
        at += width;
        limit -= limit == (size_t)-1 ? 0 : width;
    }
    return s;
}

mbchar *_mbsnset(mbchar *s, unsigned int c, size_t count) {
    return fill(s, c, count, (size_t)-1);
}

mbchar *_mbsnbset(mbchar *s, unsigned int c, size_t bytes) {
    return fill(s, c, (size_t)-1, bytes);
}

mbchar *_mbsset(mbchar *s, unsigned int c) {
    return fill(s, c, (size_t)-1, (size_t)-1);
}

/* 文字の順を逆にする (二バイトの文字の中の順は変えない)。 */
mbchar *_mbsrev(mbchar *s) {
    mbchar *at = s;
    mbchar *left;
    mbchar *right;
    size_t width;
    while (mb_read(at, &width) != 0) {
        if (width == 2) {
            mbchar first = at[0];
            at[0] = at[1];
            at[1] = first;
        }
        at += width;
    }
    for (left = s, right = at; right - left > 1; left++) {
        mbchar byte = *--right;
        *right = *left;
        *left = byte;
    }
    return s;
}
