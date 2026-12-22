/*
 * StrStrIW が同じとみなす字を、全ての単位について測る道具 (Windows 実機だけで走らせる。一度に約 5 分)。出力は
 * guest/strfold.txt に置き、sake の表を作る (crates/sake/build.rs)。
 *
 * `class`: U+0001 から U+FFFF を並べた列から各単位を探し、初めの場所の単位 (同じとみなす字のうち最も小さいもの) が自分で
 * ないものを書く。`<初め>-<終わり> =<値>` は全て同じ値、`<初め>-<終わり> +<値>` は初めの値から 1 ずつ増える値。
 *
 * `pairs`・`triples`: 同じとみなす字が単位ごとに決まるなら、同じ長さの二つの列が一致するのは各単位が一致するときだけ
 * になる。そうならない組 (列の並びで決まる字) を探し、違った組の数と初めの 300 組を `<探される側> <探す側> <答え>` で書く。
 */
#include "out.h"

IMPORT unsigned short *WINAPI StrStrIW(const unsigned short *text, const unsigned short *wanted);

typedef unsigned short U;

static U all[65536];
static U class_of[65536];
static DWORD shown;
static DWORD different;

/* 列の並びで決まりうる字: 英字、合成済み、結合文字、無視される字、合字、かなと長音・繰り返し・濁点、ハングル、数字。 */
static const U WIDE_SET[] = {
    'a', 'A', 'e', 's', 'i', 0xE1, 0xE4, 0xC4, 0xE6, 0xC6, 0xDF, 0x0301, 0x0308, 0x0300, 0x00AD, 0x200D, '-', '\'', '1', 0x2460, 0x00B9,
    0x304B, 0x30AB, 0xFF76, 0x304C, 0x3099, 0xFF9E, 0x30FC, 0xFF70, 0x309D, 0x30FD, 0x3005, 0x3042, 0x30A2, 0x3041, 0x1100, 0x1161, 0xAC00,
    0xD835, 0xDC00, 0x4E00, 0xFB01, 0x0132, 0x01C6, 0x0F71, 0x05D0, 0xFF41,
};
#define WIDE_COUNT (sizeof WIDE_SET / sizeof WIDE_SET[0])
static const U SMALL_SET[] = {'a', 'A', 0xE1, 0x0301, 0x00AD, 0x3042, 0x30FC, 0x309D, 0x3099, '-'};
#define SMALL_COUNT (sizeof SMALL_SET / sizeof SMALL_SET[0])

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

static void compare(const U *hay, const U *needle, DWORD n) {
    BOOL same = TRUE;
    BOOL got = StrStrIW(hay, needle) == hay;
    DWORD i;
    for (i = 0; i < n; i++) {
        same = same && class_of[hay[i]] == class_of[needle[i]];
    }
    if (got == same) {
        return;
    }
    different++;
    if (shown >= 300u) {
        return;
    }
    shown++;
    for (i = 0; i < n; i++) {
        hex4(hay[i]);
    }
    put(" ");
    for (i = 0; i < n; i++) {
        hex4(needle[i]);
    }
    put(got ? " 1\r\n" : " 0\r\n");
}

void entry(void) {
    DWORD i;
    DWORD a;
    DWORD b;
    U hay[4];
    U needle[4];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 1; i < 65536u; i++) {
        all[i - 1u] = (U)i;
    }
    needle[1] = 0;
    for (i = 1; i < 65536u; i++) {
        U *place;
        needle[0] = (U)i;
        place = StrStrIW(all, needle);
        class_of[i] = place == NULL ? 0 : *place;
    }
    put("class\r\n");
    for (i = 1; i < 65536u;) {
        DWORD end = i;
        BOOL rising = FALSE;
        if (class_of[i] == i) {
            i++;
            continue;
        }
        while (end < 65535u && class_of[end + 1u] == class_of[i] && class_of[end + 1u] != end + 1u) {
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
        i = end + 1u;
    }
    put("pairs\r\n");
    hay[2] = 0;
    needle[2] = 0;
    for (a = 0; a < WIDE_COUNT * WIDE_COUNT; a++) {
        hay[0] = WIDE_SET[a / WIDE_COUNT];
        hay[1] = WIDE_SET[a % WIDE_COUNT];
        for (b = 0; b < WIDE_COUNT * WIDE_COUNT; b++) {
            needle[0] = WIDE_SET[b / WIDE_COUNT];
            needle[1] = WIDE_SET[b % WIDE_COUNT];
            compare(hay, needle, 2);
        }
    }
    line("pairs different", different);
    different = 0;
    shown = 0;
    put("triples\r\n");
    hay[3] = 0;
    needle[3] = 0;
    for (a = 0; a < SMALL_COUNT * SMALL_COUNT * SMALL_COUNT; a++) {
        hay[0] = SMALL_SET[a / (SMALL_COUNT * SMALL_COUNT)];
        hay[1] = SMALL_SET[a / SMALL_COUNT % SMALL_COUNT];
        hay[2] = SMALL_SET[a % SMALL_COUNT];
        for (b = 0; b < SMALL_COUNT * SMALL_COUNT * SMALL_COUNT; b++) {
            needle[0] = SMALL_SET[b / (SMALL_COUNT * SMALL_COUNT)];
            needle[1] = SMALL_SET[b / SMALL_COUNT % SMALL_COUNT];
            needle[2] = SMALL_SET[b % SMALL_COUNT];
            compare(hay, needle, 3);
        }
    }
    line("triples different", different);
    ExitProcess(42);
}
