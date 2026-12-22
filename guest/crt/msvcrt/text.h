/*
 * 0 で終わる文字列の関数を、単位の型ごとに作るひな型。string.c が bytes.h と units.h の名前で一度ずつ取り込む。
 *
 * - UNIT・PLAIN・CHARACTER: 単位の型、比べるときの符号なしの型、探す単位の引数の型。
 * - APART(x, y): 大文字と小文字を区別しない比較の、違う単位 (小文字にした後) の答え。
 * - TOKEN: スレッドごとのデータの、TOK の続きの位置の欄。
 *
 * 探す・写す・区切る規則は二つの型で同じ (guest/crttext.golden と guest/wcstext.golden の同じ名前の行)。
 */

size_t LEN(const UNIT *s) {
    const UNIT *end = s;
    while (*end != 0) {
        end++;
    }
    return (size_t)(end - s);
}

size_t NLEN(const UNIT *s, size_t most) {
    size_t n = 0;
    while (n < most && s[n] != 0) {
        n++;
    }
    return n;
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

int NCMP(const UNIT *a, const UNIT *b, size_t n) {
    const PLAIN *x = (const PLAIN *)a;
    const PLAIN *y = (const PLAIN *)b;
    for (; n != 0; n--, x++, y++) {
        if (*x != *y) {
            return (int)*x - (int)*y;
        }
        if (*x == 0) {
            return 0;
        }
    }
    return 0;
}

int ICMP(const UNIT *a, const UNIT *b) {
    int x;
    int y;
    if (a == NULL || b == NULL) {
        invalid_parameter();
        return NOT_COMPARED;
    }
    do {
        x = tolower((PLAIN)*a++);
        y = tolower((PLAIN)*b++);
    } while (x != 0 && x == y);
    return APART(x, y);
}

/* 引数を確かめた後の NICMP。 */
static int NEAR(const UNIT *a, const UNIT *b, size_t n) {
    int x = 0;
    int y = 0;
    for (; n != 0; n--) {
        x = tolower((PLAIN)*a++);
        y = tolower((PLAIN)*b++);
        if (x == 0 || x != y) {
            break;
        }
    }
    return APART(x, y);
}

UNIT *CPY(UNIT *to, const UNIT *from) {
    UNIT *d = to;
    while ((*d++ = *from++) != 0) {
    }
    return to;
}

UNIT *NCPY(UNIT *to, const UNIT *from, size_t n) {
    UNIT *d = to;
    for (; n != 0 && *from != 0; n--) {
        *d++ = *from++;
    }
    for (; n != 0; n--) {
        *d++ = 0;
    }
    return to;
}

UNIT *CAT(UNIT *to, const UNIT *from) {
    CPY(to + LEN(to), from);
    return to;
}

UNIT *NCAT(UNIT *to, const UNIT *from, size_t n) {
    UNIT *d = to;
    if (n == 0) {
        return to;
    }
    d += LEN(to);
    for (; n != 0 && *from != 0; n--) {
        *d++ = *from++;
    }
    *d = 0;
    return to;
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

UNIT *RCHR(const UNIT *s, CHARACTER c) {
    const UNIT *last = NULL;
    for (;; s++) {
        if (*s == (UNIT)c) {
            last = s;
        }
        if (*s == 0) {
            return (UNIT *)last;
        }
    }
}

UNIT *STR(const UNIT *haystack, const UNIT *needle) {
    size_t n = LEN(needle);
    if (n == 0) {
        return (UNIT *)haystack;
    }
    for (; *haystack != 0; haystack++) {
        if (*haystack == *needle && NCMP(haystack, needle, n) == 0) {
            return (UNIT *)haystack;
        }
    }
    return NULL;
}

/* 集合に入るか (終わりの 0 は入らない)。Windows と同じく、文字列が空でも集合を読む。 */
static int MEMBER(UNIT c, const UNIT *set) {
    for (; *set != 0; set++) {
        if (*set == c) {
            return 1;
        }
    }
    return 0;
}

size_t SPN(const UNIT *s, const UNIT *set) {
    size_t n = 0;
    while (MEMBER(s[n], set)) {
        n++;
    }
    return n;
}

size_t CSPN(const UNIT *s, const UNIT *set) {
    size_t n = 0;
    while (!MEMBER(s[n], set) && s[n] != 0) {
        n++;
    }
    return n;
}

UNIT *PBRK(const UNIT *s, const UNIT *set) {
    s += CSPN(s, set);
    return *s != 0 ? (UNIT *)s : NULL;
}

/* 続きの位置はスレッドごとのデータに覚える。先頭の区切りを飛ばし、区切りか終端までを返す。区切りには終端を書いて続きを
 * その次に覚える。列が無ければ NULL。 */
UNIT *TOK(UNIT *text, const UNIT *delims) {
    ThreadData *data = thread_data();
    UNIT *start = text != NULL ? text : data->TOKEN;
    UNIT *end;
    start += SPN(start, delims);
    if (*start == 0) {
        data->TOKEN = start;
        return NULL;
    }
    end = start + CSPN(start, delims);
    if (*end != 0) {
        *end = 0;
        end++;
    }
    data->TOKEN = end;
    return start;
}

/* ASCII の大文字と小文字だけを、その場で写す。 */
UNIT *LWR(UNIT *text) {
    UNIT *at;
    if (text == NULL) {
        invalid_parameter();
        return NULL;
    }
    for (at = text; *at != 0; at++) {
        *at = (UNIT)tolower((PLAIN)*at);
    }
    return text;
}

UNIT *UPR(UNIT *text) {
    UNIT *at;
    if (text == NULL) {
        invalid_parameter();
        return NULL;
    }
    for (at = text; *at != 0; at++) {
        *at = (UNIT)toupper((PLAIN)*at);
    }
    return text;
}

UNIT *DUP(const UNIT *s) {
    size_t n;
    UNIT *copy;
    if (s == NULL) {
        return NULL;
    }
    n = (LEN(s) + 1) * sizeof(UNIT);
    copy = (UNIT *)allocate(n);
    if (copy != NULL) {
        memcpy(copy, s, n);
    }
    return copy;
}
