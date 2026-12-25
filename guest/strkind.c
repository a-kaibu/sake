/*
 * 同じとみなすかが字の並びで決まる単位を、並べ方のキー (LCMapStringW の LCMAP_SORTKEY と NORM_IGNORECASE) から見分ける
 * 道具と、残りの単位では二つの列が単位ごとに同じときだけ StrStrIW で一致することの乱択の確かめ (Windows 実機だけで走らせる)。
 *
 * `kind`: 単位 u を `b` と `b` の間、`c` と `c` の間に置いたキーの初めの節 (01 の前) が、u の分の長さ 2 (0xFD 以上で始まる
 * なら 4) で両方とも同じなら平らな単位。長さ 0 で 5 番目の節 (記号の位置) があるものも平ら。他を `<初め>-<終わり> <印>` で
 * 書く: `i` は分の長さ 0、`r` は前の字で変わる、`x` はそれ以外の長さ。
 *
 * `random`: 平らな単位 (同じとみなす仲間から選ぶ) の長さ 2 から 5 の列の組で、StrStrIW の一致と、一単位ずつの StrStrIW の
 * 一致が全ての単位で揃うことが違う組の数と、初めの 50 組。
 */
#include "out.h"

typedef unsigned short U;
IMPORT U *WINAPI StrStrIW(const U *text, const U *wanted);
IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const U *from, int from_len, U *to, int to_len);

#define LCMAP_SORTKEY 0x400u
#define NORM_IGNORECASE 1u

static U plain[65536];
static DWORD plain_count;
static unsigned char key_b[512];
static unsigned char key_c[512];
static DWORD seed = 20261222u;

static void hex4(DWORD value) {
    char digits[5];
    int i;
    for (i = 0; i < 4; i++) {
        DWORD nibble = (value >> (12 - 4 * i)) & 0xFu;
        digits[i] = (char)(nibble < 10 ? '0' + nibble : 'a' + (nibble - 10));
    }
    digits[4] = 0;
    put(digits);
}

/* `around` で挟んだ `unit` のキーの初めの節の長さ。 */
static int key_of(U around, U unit, unsigned char *key) {
    U text[3];
    int n = 0;
    text[0] = around;
    text[1] = unit;
    text[2] = around;
    LCMapStringW(0x400u, LCMAP_SORTKEY | NORM_IGNORECASE, text, 3, (U *)(void *)key, 512);
    while (key[n] != 1) {
        n++;
    }
    return n;
}

/* 5 番目の節が空でないか。 */
static BOOL special(const unsigned char *key) {
    int section = 0;
    int i = 0;
    while (section < 4) {
        if (key[i] == 1) {
            section++;
        }
        i++;
    }
    return key[i] != 0;
}

static char kind(U unit) {
    int n = key_of('b', unit, key_b);
    int m = key_of('c', unit, key_c);
    int i;
    if (n == 4) {
        return special(key_b) ? 'p' : 'i';
    }
    if (n != m) {
        return 'r';
    }
    for (i = 2; i < n - 2; i++) {
        if (key_b[i] != key_c[i]) {
            return 'r';
        }
    }
    return n == 6 || (n == 8 && key_b[2] >= 0xFDu) ? 'p' : 'x';
}

static DWORD next(void) {
    seed = seed * 1664525u + 1013904223u;
    return seed >> 8;
}

/* 平らな単位。英字・かな・ラテン文字の多い所を半分にする。 */
static U pick(void) {
    DWORD n = next();
    if (n & 1u) {
        U unit = (U)(1u + next() % 0x24Fu);
        DWORD i;
        for (i = 0; i < plain_count && plain[i] <= unit; i++) {
            if (plain[i] == unit) {
                return unit;
            }
        }
    }
    return plain[next() % plain_count];
}

/* `unit` の仲間 (並べ方で近い平らな単位。半分はそのまま)。 */
static U near(U unit) {
    static const U PAIRS[][2] = {{'a', 0xAA}, {'a', 0x1D43}, {'1', 0xB9}, {'1', 0x2460}, {'k', 0x212A}, {'s', 0x17F}, {0xE5, 0x212B}, {0x30A2, 0x3042}};
    DWORD n = next() % 8u;
    if (n < 4u) {
        return unit;
    }
    if (n == 4u && unit >= 'a' && unit <= 'z') {
        return (U)(unit - 32u);
    }
    if (n == 5u && unit >= 'A' && unit <= 'Z') {
        return (U)(unit + 32u);
    }
    if (n == 6u) {
        n = next() % (sizeof PAIRS / sizeof PAIRS[0]);
        return unit == PAIRS[n][0] ? PAIRS[n][1] : unit == PAIRS[n][1] ? PAIRS[n][0] : unit;
    }
    return n == 7u ? pick() : unit;
}

void entry(void) {
    DWORD i;
    DWORD different = 0;
    DWORD matched = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("kind\r\n");
    for (i = 1; i < 65536u;) {
        char mark = kind((U)i);
        DWORD end = i;
        while (end < 65535u && kind((U)(end + 1u)) == mark) {
            end++;
        }
        if (mark == 'p') {
            DWORD k;
            for (k = i; k <= end; k++) {
                plain[plain_count] = (U)k;
                plain_count++;
            }
        } else {
            char text[4];
            hex4(i);
            put("-");
            hex4(end);
            text[0] = ' ';
            text[1] = mark;
            text[2] = 0;
            put(text);
            put("\r\n");
        }
        i = end + 1u;
    }
    line("plain", plain_count);
    put("random\r\n");
    for (i = 0; i < 3000000u; i++) {
        U hay[6];
        U needle[6];
        DWORD n = 2u + next() % 4u;
        DWORD k;
        BOOL same = TRUE;
        BOOL got;
        for (k = 0; k < n; k++) {
            U one[2];
            U two[2];
            hay[k] = pick();
            needle[k] = near(hay[k]);
            one[0] = hay[k];
            two[0] = needle[k];
            one[1] = two[1] = 0;
            same = same && StrStrIW(one, two) != NULL;
        }
        hay[n] = needle[n] = 0;
        got = StrStrIW(hay, needle) == hay;
        matched += (DWORD)same;
        if (got != same) {
            different++;
            if (different <= 50u) {
                for (k = 0; k < n; k++) {
                    hex4(hay[k]);
                }
                put(" ");
                for (k = 0; k < n; k++) {
                    hex4(needle[k]);
                }
                put(got ? " 1\r\n" : " 0\r\n");
            }
        }
    }
    line("matched", matched);
    line("different", different);
    ExitProcess(42);
}
