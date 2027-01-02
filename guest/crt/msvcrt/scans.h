/*
 * 単位ごとに読む、長さ・比較・探索のひな型 (名前は text.h と同じ)。string.c がワイド文字の分を text.h の前に取り込む。
 * バイトの分は memory.c が語の単位で読む。
 */

size_t LEN(const UNIT *s) {
    const UNIT *end = s;
    while (*end != 0) {
        end++;
    }
    return (size_t)(end - s);
}

int CMP(const UNIT *a, const UNIT *b) {
    const PLAIN *x = (const PLAIN *)a;
    const PLAIN *y = (const PLAIN *)b;
    while (*x != 0 && *x == *y) {
        x++;
        y++;
    }
    return *x == *y ? 0 : (*x < *y ? -1 : 1);
}

UNIT *CHR(const UNIT *s, CHARACTER c) {
    for (;; s++) {
        if (*s == (UNIT)c) {
            return (UNIT *)s;
        }
        if (*s == 0) {
            return NULL;
        }
    }
}

int NCMP(const UNIT *a, const UNIT *b, size_t n);

UNIT *STR(const UNIT *haystack, const UNIT *needle) {
    size_t n = LEN(needle);
    if (n == 0) {
        return (UNIT *)haystack;
    }
    /* 先頭の単位の現れる所だけを比べる。 */
    for (; (haystack = CHR(haystack, (PLAIN)*needle)) != NULL; haystack++) {
        if (NCMP(haystack, needle, n) == 0) {
            return (UNIT *)haystack;
        }
    }
    return NULL;
}
