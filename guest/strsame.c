/*
 * StrStrW (大小を区別する) が、二字目からの字として同じとみなす字を、全ての単位について測る道具 (Windows 実機だけで
 * 走らせる)。
 *
 * `class`: 並べ方のキー (LCMapStringW の LCMAP_SORTKEY、`b` で挟んだ列) の同じ単位をまとめ、仲間のうち最も小さい単位が自分で
 * ない平らな単位を `<初め>-<終わり> =<値>` (全て同じ値) か `<初め>-<終わり> +<値>` (1 ずつ増える値) で書く。どの行の単位も、
 * `bub` が `bvb` の中から StrStrW で見つかることを確かめ、見つからなければ `missed <単位>` を書く。
 *
 * `random`: 平らな単位の長さ 2 から 5 の列の組で、StrStrW の一致と、初めの字が同じ単位で残りの字の仲間が同じことが違う組の数。
 */
#include "out.h"

typedef unsigned short U;
IMPORT U *WINAPI StrStrW(const U *text, const U *wanted);
IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const U *from, int from_len, U *to, int to_len);

#define LCMAP_SORTKEY 0x400u
#define KEY_BYTES 64

static U plain[65536];
static DWORD plain_count;
static U class_of[65536];
static unsigned char keys[65536][KEY_BYTES];
static U table[1u << 18];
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
    LCMapStringW(0x400u, LCMAP_SORTKEY, text, 3, (U *)(void *)key, 512);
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

/* `unit` のキーの同じ最も小さい単位 (開番地の表)。 */
static U smallest(U unit) {
    U text[3];
    unsigned char *key = keys[unit];
    DWORD hash = 2166136261u;
    int i;
    int n;
    text[0] = 'b';
    text[1] = unit;
    text[2] = 'b';
    n = LCMapStringW(0x400u, LCMAP_SORTKEY, text, 3, (U *)(void *)key, KEY_BYTES);
    for (i = 0; i < n; i++) {
        hash = (hash ^ key[i]) * 16777619u;
    }
    for (hash = (hash ^ (hash >> 15)) & 0x3FFFFu; table[hash] != 0; hash = (hash + 1u) & 0x3FFFFu) {
        const unsigned char *other = keys[table[hash]];
        BOOL same = TRUE;
        for (i = 0; i < KEY_BYTES; i++) {
            same = same && other[i] == key[i];
        }
        if (same) {
            return table[hash];
        }
    }
    table[hash] = unit;
    return unit;
}

static BOOL found(U a, U b) {
    U text[4];
    U wanted[4];
    text[0] = text[2] = wanted[0] = wanted[2] = 'b';
    text[1] = a;
    wanted[1] = b;
    text[3] = wanted[3] = 0;
    return StrStrW(text, wanted) == text;
}

void entry(void) {
    DWORD i;
    DWORD different = 0;
    DWORD matched = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 1; i < 65536u; i++) {
        class_of[i] = (U)i;
        if (kind((U)i) == 'p') {
            plain[plain_count] = (U)i;
            plain_count++;
            class_of[i] = smallest((U)i);
        }
    }
    put("class\r\n");
    for (i = 1; i < 65536u;) {
        DWORD end = i;
        DWORD k;
        BOOL rising = FALSE;
        if (class_of[i] == i) {
            i++;
            continue;
        }
        while (end < 65535u && class_of[end + 1u] == class_of[i]) {
            end++;
        }
        if (end == i) {
            while (end < 65535u && class_of[end + 1u] == class_of[i] + (end + 1u - i) && class_of[end + 1u] != end + 1u) {
                end++;
            }
            rising = end != i;
        }
        hex4(i);
        put("-");
        hex4(end);
        put(rising ? " +" : " =");
        hex4(class_of[i]);
        put("\r\n");
        for (k = i; k <= end; k++) {
            if (!found(class_of[k], (U)k) || !found((U)k, class_of[k])) {
                put("missed ");
                hex4(k);
                put("\r\n");
            }
        }
        i = end + 1u;
    }
    line("plain", plain_count);
    put("random\r\n");
    for (i = 0; i < 3000000u; i++) {
        U text[6];
        U wanted[6];
        DWORD n = 2u + next() % 4u;
        DWORD k;
        BOOL same = TRUE;
        for (k = 0; k < n; k++) {
            DWORD how = next() % 8u;
            U unit = plain[(next() & 1u) != 0 ? next() % plain_count : next() % 600u];
            text[k] = unit;
            wanted[k] = unit;
            if (how == 0) {
                wanted[k] = class_of[unit];
            } else if (how == 1 && unit < 0x250u) {
                wanted[k] = plain[(next() % 600u)];
            } else if (how == 2 && ((unit >= 'a' && unit <= 'z') || (unit >= 0x30A1 && unit <= 0x30F3))) {
                wanted[k] = (U)(unit >= 0x30A1 ? unit - 0x60 : unit - 32);
            } else if (how == 3 && (next() & 7u) == 0) {
                wanted[k] = plain[next() % plain_count];
            }
            same = same && (k == 0 ? text[k] == wanted[k] : class_of[text[k]] == class_of[wanted[k]]);
        }
        text[n] = wanted[n] = 0;
        matched += (DWORD)same;
        if ((StrStrW(text, wanted) == text) != same) {
            different++;
            if (different <= 50u) {
                for (k = 0; k < n; k++) {
                    hex4(text[k]);
                }
                put(" ");
                for (k = 0; k < n; k++) {
                    hex4(wanted[k]);
                }
                put(same ? " 0\r\n" : " 1\r\n");
            }
        }
    }
    line("matched", matched);
    line("different", different);
    ExitProcess(42);
}
