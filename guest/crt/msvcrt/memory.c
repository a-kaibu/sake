#include "internal.h"

/* ---- メモリと、バイトの文字列を読み進める関数 ---------------------------------------------- */

/* 機械語の幅の語で進める。読むだけの走査は、語の境に揃えた番地から読む (一つの語は頁をまたがないので、求める位置より先の
 * バイトを読んでもアクセスは失敗しない。Windows の msvcrt も同じ読み方をする)。 */
typedef size_t __attribute__((may_alias)) word;
/* 揃っていない番地の語 (写す道だけで使う。読み書きする範囲は引数の中)。 */
typedef size_t __attribute__((may_alias, aligned(1))) loose_word;

#define WORD_BYTES sizeof(word)
#define EVERY_BYTE ((size_t)-1 / 0xFF)
/* 語のどれかのバイトが 0 なら 0 でない。 */
#define ZERO_IN(v) (((v) - EVERY_BYTE) & ~(v) & (EVERY_BYTE * 0x80))
#define UNALIGNED(p) (((size_t)(p) & (WORD_BYTES - 1)) != 0)

/* 下の番地から写す。書き先が元より前か、重ならないときに使う。 */
static void copy_up(unsigned char *d, const unsigned char *s, size_t n) {
#ifdef _WIN64
    for (; n >= WORD_BYTES; n -= WORD_BYTES, d += WORD_BYTES, s += WORD_BYTES) {
        *(loose_word *)d = *(const loose_word *)s;
    }
    while (n-- != 0) {
        *d++ = *s++;
    }
#else
    /* REP MOVS は sake が頁ごとにまとめて写す。 */
    size_t words = n / WORD_BYTES;
    size_t rest = n % WORD_BYTES;
    __asm__ volatile("rep movsl" : "+D"(d), "+S"(s), "+c"(words) : : "memory");
    __asm__ volatile("rep movsb" : "+D"(d), "+S"(s), "+c"(rest) : : "memory");
#endif
}

/* 上の番地から写す。書き先が元の中から始まるときに使う。 */
static void copy_down(unsigned char *d, const unsigned char *s, size_t n) {
    for (; n >= WORD_BYTES; n -= WORD_BYTES) {
        *(loose_word *)(d + n - WORD_BYTES) = *(const loose_word *)(s + n - WORD_BYTES);
    }
    while (n != 0) {
        n--;
        d[n] = s[n];
    }
}

void *memmove(void *to, const void *from, size_t n) {
    if ((size_t)to - (size_t)from >= n) {
        copy_up((unsigned char *)to, (const unsigned char *)from, n);
    } else {
        copy_down((unsigned char *)to, (const unsigned char *)from, n);
    }
    return to;
}

/* Windows の msvcrt.dll の memcpy は、重なる範囲でも memmove と同じ結果になる (guest/crt.golden の memcpy.overlap の行)。 */
void *memcpy(void *to, const void *from, size_t n) {
    return memmove(to, from, n);
}

void *memset(void *to, int value, size_t n) {
    unsigned char *d = (unsigned char *)to;
    size_t filled = EVERY_BYTE * (unsigned char)value;
#ifdef _WIN64
    for (; n >= WORD_BYTES; n -= WORD_BYTES, d += WORD_BYTES) {
        *(loose_word *)d = filled;
    }
    while (n-- != 0) {
        *d++ = (unsigned char)value;
    }
#else
    size_t words = n / WORD_BYTES;
    size_t rest = n % WORD_BYTES;
    __asm__ volatile("rep stosl" : "+D"(d), "+c"(words) : "a"(filled) : "memory");
    __asm__ volatile("rep stosb" : "+D"(d), "+c"(rest) : "a"(filled) : "memory");
#endif
    return to;
}

/* 語で比べるのは、二つの番地が語の境から同じだけずれているときだけ (揃えた語は頁をまたがないので、違うバイトより先を
 * 読んでも失敗しない)。 */
int memcmp(const void *a, const void *b, size_t n) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    if (!UNALIGNED((size_t)x - (size_t)y)) {
        for (; n != 0 && UNALIGNED(x) && *x == *y; n--, x++, y++) {
        }
        if (!UNALIGNED(x)) {
            while (n >= WORD_BYTES && *(const word *)x == *(const word *)y) {
                n -= WORD_BYTES;
                x += WORD_BYTES;
                y += WORD_BYTES;
            }
        }
    }
    for (; n != 0; n--, x++, y++) {
        if (*x != *y) {
            return *x < *y ? -1 : 1;
        }
    }
    return 0;
}

void *memchr(const void *p, int value, size_t n) {
    const unsigned char *s = (const unsigned char *)p;
    unsigned char wanted = (unsigned char)value;
    size_t spread = EVERY_BYTE * wanted;
    for (; n != 0 && UNALIGNED(s); n--, s++) {
        if (*s == wanted) {
            return (void *)s;
        }
    }
    while (n >= WORD_BYTES && ZERO_IN(*(const word *)s ^ spread) == 0) {
        n -= WORD_BYTES;
        s += WORD_BYTES;
    }
    for (; n != 0; n--, s++) {
        if (*s == wanted) {
            return (void *)s;
        }
    }
    return NULL;
}

size_t strlen(const char *text) {
    const char *s = text;
    for (; UNALIGNED(s); s++) {
        if (*s == 0) {
            return (size_t)(s - text);
        }
    }
    while (ZERO_IN(*(const word *)s) == 0) {
        s += WORD_BYTES;
    }
    while (*s != 0) {
        s++;
    }
    return (size_t)(s - text);
}

char *strchr(const char *s, int c) {
    char wanted = (char)c;
    size_t spread = EVERY_BYTE * (unsigned char)c;
    for (; UNALIGNED(s); s++) {
        if (*s == wanted) {
            return (char *)s;
        }
        if (*s == 0) {
            return NULL;
        }
    }
    for (;;) {
        size_t v = *(const word *)s;
        if ((ZERO_IN(v) | ZERO_IN(v ^ spread)) != 0) {
            break;
        }
        s += WORD_BYTES;
    }
    for (;; s++) {
        if (*s == wanted) {
            return (char *)s;
        }
        if (*s == 0) {
            return NULL;
        }
    }
}

/* 先頭の文字のある語だけをバイトで見る (呼ぶたびに語の境まで進め直さない)。 */
char *strstr(const char *haystack, const char *needle) {
    size_t n = strlen(needle);
    char first = needle[0];
    size_t spread = EVERY_BYTE * (unsigned char)first;
    const char *s = haystack;
    if (n == 0) {
        return (char *)haystack;
    }
    for (;;) {
        const char *end;
        if (!UNALIGNED(s)) {
            size_t v = *(const word *)s;
            while ((ZERO_IN(v) | ZERO_IN(v ^ spread)) == 0) {
                s += WORD_BYTES;
                v = *(const word *)s;
            }
        }
        end = s + WORD_BYTES - ((size_t)s & (WORD_BYTES - 1));
        for (; s != end; s++) {
            if (*s == 0) {
                return NULL;
            }
            if (*s == first && (n == 1 || (s[1] == needle[1] && strncmp(s, needle, n) == 0))) {
                return (char *)s;
            }
        }
    }
}

int strcmp(const char *a, const char *b) {
    const unsigned char *x = (const unsigned char *)a;
    const unsigned char *y = (const unsigned char *)b;
    if (!UNALIGNED((size_t)x - (size_t)y)) {
        for (; UNALIGNED(x) && *x != 0 && *x == *y; x++, y++) {
        }
        if (!UNALIGNED(x)) {
            while (*(const word *)x == *(const word *)y && ZERO_IN(*(const word *)x) == 0) {
                x += WORD_BYTES;
                y += WORD_BYTES;
            }
        }
    }
    while (*x != 0 && *x == *y) {
        x++;
        y++;
    }
    return *x == *y ? 0 : (*x < *y ? -1 : 1);
}
