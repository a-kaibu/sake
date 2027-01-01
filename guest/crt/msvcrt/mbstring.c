#include "internal.h"

/* ---- 多バイトの文字列 (_mbs*) ------------------------------------------------------------------
 * 文字は一バイトか、先行バイトと次のバイトの二バイト (値は先行バイトが上)。先行バイトは _setmbcp のコード
 * ページ (mbctype.c) で、後ろが 0 の先行バイトは文字列の終わりに数える。一バイトだけのコードページ (_getmbcp が 0) では、
 * 実機は str* に任せる: 探す字は下位 8 ビット、_mbsncmp は差を返し、_mbsncat は 0 を一つだけ書く。 */

typedef unsigned char mbchar;

/* s の先頭の文字の値を返し、バイト数を width に置く。終わりは 0 (バイト数 1)。 */
static unsigned int mb_read(const mbchar *s, size_t *width) {
    if (_ismbblead(*s)) {
        *width = s[1] != 0 ? 2 : 1;
        return s[1] != 0 ? (unsigned int)s[0] << 8 | s[1] : 0;
    }
    *width = 1;
    return *s;
}

size_t _mbclen(const mbchar *s) {
    return _ismbblead(*s) ? 2 : 1;
}

mbchar *_mbsinc(const mbchar *s) {
    if (s == NULL) {
        invalid_parameter();
        return NULL;
    }
    return (mbchar *)s + _mbclen(s);
}

/* at の前の文字の先頭。at の手前に続く先行バイトの数の偶奇で決まる。 */
mbchar *_mbsdec(const mbchar *start, const mbchar *at) {
    const mbchar *back;
    if (start == NULL || at == NULL) {
        invalid_parameter();
        return NULL;
    }
    if (start >= at) {
        return NULL;
    }
    back = at - 1;
    while (back > start && _ismbblead(back[-1])) {
        back--;
    }
    return (mbchar *)at - 1 - ((at - 1 - back) & 1);
}

unsigned int _mbsnextc(const mbchar *s) {
    return _ismbblead(*s) ? (unsigned int)s[0] << 8 | s[1] : *s;
}

/* 先頭から count 文字のバイト数 (終わりで止まる)。 */
static size_t bytes_of(const mbchar *s, size_t count) {
    size_t at = 0;
    size_t width;
    while (count-- != 0 && mb_read(s + at, &width) != 0) {
        at += width;
    }
    return at;
}

/* 先頭から bytes バイトに入る文字の数。 */
static size_t chars_in(const mbchar *s, size_t bytes) {
    size_t at = 0;
    size_t count = 0;
    size_t width;
    while (mb_read(s + at, &width) != 0 && at + width <= bytes) {
        at += width;
        count++;
    }
    return count;
}

size_t _mbslen(const mbchar *s) {
    return chars_in(s, (size_t)-1);
}

/* _mbstrlen は _setmbcp ではなくロケールのコードページで数える。"C" のロケールではバイトの数。 */
size_t _mbstrlen(const char *s) {
    return strlen(s);
}

size_t _mbsnccnt(const mbchar *s, size_t bytes) {
    return chars_in(s, bytes);
}

size_t _mbsnbcnt(const mbchar *s, size_t count) {
    return bytes_of(s, count);
}

mbchar *_mbsninc(const mbchar *s, size_t count) {
    return s == NULL ? NULL : (mbchar *)s + bytes_of(s, count);
}

void _mbccpy(mbchar *to, const mbchar *from) {
    to[0] = from[0];
    if (_ismbblead(from[0])) {
        to[1] = from[1];
    }
}

/* ---- 探す ---- */

mbchar *_mbschr(const mbchar *s, unsigned int c) {
    size_t width;
    unsigned int at;
    if (s == NULL) {
        invalid_parameter();
        return NULL;
    }
    if (_getmbcp() == 0) {
        return (mbchar *)strchr((const char *)s, (int)c);
    }
    for (;; s += width) {
        at = mb_read(s, &width);
        if (at == c) {
            return at != 0 || *s == 0 ? (mbchar *)s : NULL;
        }
        if (at == 0) {
            return NULL;
        }
    }
}

/* 後ろの無い先行バイトで終わる文字列は、まだ見つかっていなければ終わりの 0 を返す (実機)。 */
mbchar *_mbsrchr(const mbchar *s, unsigned int c) {
    const mbchar *found = NULL;
    size_t width;
    unsigned int at;
    if (s == NULL) {
        invalid_parameter();
        return NULL;
    }
    if (_getmbcp() == 0) {
        return (mbchar *)strrchr((const char *)s, (int)c);
    }
    do {
        at = mb_read(s, &width);
        if (_ismbblead(*s) && s[1] == 0) {
            return (mbchar *)(found != NULL ? found : s + 1);
        }
        if (at == c) {
            found = s;
        }
        s += width;
    } while (at != 0);
    return (mbchar *)found;
}

mbchar *_mbsstr(const mbchar *s, const mbchar *part) {
    size_t width;
    size_t length;
    if (s == NULL || part == NULL) {
        invalid_parameter();
        return NULL;
    }
    length = strlen((const char *)part);
    if (length == 0) {
        return (mbchar *)s;
    }
    for (; mb_read(s, &width) != 0; s += width) {
        if (strncmp((const char *)s, (const char *)part, length) == 0) {
            return (mbchar *)s;
        }
    }
    return NULL;
}

/* 文字 c が set の文字のどれかか。set の終わりの後ろの無い先行バイトは、どの文字にも合う。 */
static int mb_among(unsigned int c, const mbchar *set) {
    size_t width;
    unsigned int at;
    for (; (at = mb_read(set, &width)) != 0; set += width) {
        if (at == c) {
            return 1;
        }
    }
    return *set != 0;
}

/* 先頭から、set の文字である (inside) か、でない文字が続くバイト数。でない文字を数えるときは、終わりの後ろの無い先行バイトも
 * 数える (実機)。 */
static size_t span(const mbchar *s, const mbchar *set, int inside) {
    size_t at = 0;
    size_t width;
    unsigned int c;
    while ((c = mb_read(s + at, &width)) != 0 && mb_among(c, set) == inside) {
        at += width;
    }
    if (!inside && c == 0 && s[at] != 0) {
        at++;
    }
    return at;
}

size_t _mbsspn(const mbchar *s, const mbchar *set) {
    if (s == NULL || set == NULL) {
        invalid_parameter();
        return 0;
    }
    return span(s, set, 1);
}

size_t _mbscspn(const mbchar *s, const mbchar *set) {
    if (s == NULL || set == NULL) {
        invalid_parameter();
        return 0;
    }
    return span(s, set, 0);
}

mbchar *_mbspbrk(const mbchar *s, const mbchar *set) {
    size_t at;
    if (s == NULL || set == NULL) {
        invalid_parameter();
        return NULL;
    }
    at = span(s, set, 0);
    return s[at] != 0 ? (mbchar *)s + at : NULL;
}

mbchar *_mbsspnp(const mbchar *s, const mbchar *set) {
    size_t at;
    if (s == NULL || set == NULL) {
        invalid_parameter();
        return NULL;
    }
    at = span(s, set, 1);
    return s[at] != 0 ? (mbchar *)s + at : NULL;
}

/* 区切りの文字で切る。続きはスレッドごとに覚える (strtok とは別)。 */
mbchar *_mbstok(mbchar *s, const mbchar *set) {
    ThreadData *data = thread_data();
    mbchar *start;
    size_t width;
    unsigned int c;
    if (set == NULL) {
        invalid_parameter();
        return NULL;
    }
    if (s == NULL) {
        s = data->mb_token;
    }
    if (s == NULL) {
        return NULL;
    }
    start = s + span(s, set, 1);
    for (s = start; (c = mb_read(s, &width)) != 0 && !mb_among(c, set); s += width) {
    }
    if (c != 0) {
        size_t i;
        for (i = 0; i < width; i++) {
            s[i] = 0;
        }
        data->mb_token = s + width;
    } else {
        /* 終わりの後ろの無い先行バイトは 0 にする (実機)。 */
        *s = 0;
        data->mb_token = s;
    }
    return mb_read(start, &width) == 0 ? NULL : start;
}
