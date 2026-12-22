/*
 * shlwapi の部分文字列を探す関数 (StrStr・StrStrI・StrRStrI) の格子 (guest/strgrid.c は A、guest/strgridw.c は W)。
 * `SG_WIDE` を 0 か 1 にしてから読む。
 *
 * 字の組 (`SETS`) ごとに、4 つの字を長さ 0 から 4 まで並べた全ての列 (341 個) を探される側とし、同じ字を長さ 0 から 2 まで
 * 並べた全ての列 (21 個) と手で選んだ長さ 3 の列 (3 個) を探す側として、探される側の列ごとに一行
 * `s<組><番号>=<列> <関数>:<結果の列> ...` を書く。結果は探す側ごとに一字で、見つかった場所 (初めからの単位の数) か、
 * NULL の `-`。関数は `ss` (StrStr)・`si` (StrStrI) と、StrRStrI の `rN` (終わりが NULL)・`r<数>` (終わりが初めから <数>
 * 単位。長さまで)。どの呼び出しも最後のエラーを変えないことを、行の終わりの `!<16 進>` が無いことで見る。
 *
 * 続いて、NULL の引数の答え (`null` の行) を書く。
 *
 * 字の書き方: 0x21-0x7e はそのまま、他は `%<16 進>`。
 */
#ifndef SAKE_GUEST_STRGRID_H
#define SAKE_GUEST_STRGRID_H

#include "out.h"

#if SG_WIDE
typedef unsigned short TCH;
#define SG(name) name##W
#else
typedef unsigned char TCH;
#define SG(name) name##A
#endif

IMPORT TCH *WINAPI SG(StrStr)(const TCH *text, const TCH *wanted);
IMPORT TCH *WINAPI SG(StrStrI)(const TCH *text, const TCH *wanted);
IMPORT TCH *WINAPI SG(StrRStrI)(const TCH *text, const TCH *last, const TCH *wanted);

#define MARK 1234u
#define SYMBOLS 4u
#define LONGEST 4u
#define WANTED 24u

static const TCH SETS[][SYMBOLS] = {
#if SG_WIDE
    {'a', 'A', 'b', 0x30BD},          /* 大小の字と、大小の無い字 */
    {'a', 0xE1, 0xC1, 0xAA},          /* 合成済みの á・Á と、上付きの a */
    {'k', 0x212A, 0x00AD, 0xFF4B},    /* ケルビン記号、無視されるソフトハイフン、全角の k */
    {0xD835, 0xDC00, 0x3042, 0x30A2}, /* サロゲートの対、ひらがなとカタカナ */
    {'a', 0x30FC, 0x30FD, 0x3042},    /* 前の字で変わる長音と繰り返しの印 */
    {0x4E00, 0x3005, 0x309E, 0xFF70}, /* 漢字と、別の組の印 */
#else
    {'a', 'A', 'b', 0x83},     /* 0x83 は 932 の先頭のバイト (1252 では ƒ)、`a`・`A`・`b` は 932 の後ろのバイトにもなる */
    {'a', 0xE9, 0xC9, 0x81},   /* 1252 の é・É。932 ではどちらも並びを作る (0xE9 は先頭、0xC9 は半角カナ) */
    {'a', 0xAD, 0xAA, 0xB0},   /* 1252 のソフトハイフン・ª・度の印。932 では半角カナと半角の長音 */
#endif
};
#define SET_COUNT (sizeof SETS / sizeof SETS[0])

/* 手で選んだ長さ 3 の探す側 (字の組の中の番号)。 */
static const unsigned char THREES[3][3] = {{0, 0, 2}, {2, 1, 0}, {3, 0, 1}};

static TCH text[LONGEST + 1u];
static TCH wanted[4];
static char row_text[4096];
static DWORD row_len;

static void add(char c) {
    row_text[row_len] = c;
    row_len++;
}

static void add_text(const char *s) {
    while (*s != 0) {
        add(*s);
        s++;
    }
}

static void add_dec(DWORD value) {
    char digits[11];
    int at = 10;
    digits[10] = 0;
    do {
        at--;
        digits[at] = (char)('0' + value % 10u);
        value /= 10u;
    } while (value != 0);
    add_text(digits + at);
}

static void add_unit(DWORD unit) {
    static const char HEX[] = "0123456789abcdef";
    int shift;
    if (unit >= 0x21u && unit <= 0x7eu) {
        add((char)unit);
        return;
    }
    add('%');
    for (shift = SG_WIDE ? 12 : 4; shift >= 0; shift -= 4) {
        add(HEX[(unit >> shift) & 0xFu]);
    }
}

static void flush(void) {
    DWORD error = GetLastError();
    DWORD written = 0;
    if (error != MARK) {
        add('!');
        add_dec(error);
    }
    add_text("\r\n");
    WriteFile(out, row_text, row_len, &written, NULL);
    row_len = 0;
}

/* `count` 番目の列 (`SYMBOLS` 進の `length` 桁) を `to` へ。 */
static void spell(TCH *to, const TCH *symbols, DWORD length, DWORD k) {
    DWORD i;
    for (i = 0; i < length; i++) {
        to[length - 1u - i] = symbols[k % SYMBOLS];
        k /= SYMBOLS;
    }
    to[length] = 0;
}

static void want(const TCH *symbols, DWORD index) {
    if (index == 0u) {
        spell(wanted, symbols, 0, 0);
    } else if (index < 5u) {
        spell(wanted, symbols, 1, index - 1u);
    } else if (index < 21u) {
        spell(wanted, symbols, 2, index - 5u);
    } else {
        DWORD i;
        for (i = 0; i < 3u; i++) {
            wanted[i] = symbols[THREES[index - 21u][i]];
        }
        wanted[3] = 0;
    }
}

static void add_place(const TCH *place) {
    if (place == NULL) {
        add('-');
    } else {
        add((char)('0' + (int)(place - text)));
    }
}

static void row(DWORD set, DWORD index, DWORD length) {
    const TCH *symbols = SETS[set];
    DWORD i;
    DWORD end;
    add('s');
    add((char)('a' + (int)set));
    add_dec(index);
    add('=');
    for (i = 0; i < length; i++) {
        add_unit(text[i]);
    }
    SetLastError(MARK);
    add_text(" ss:");
    for (i = 0; i < WANTED; i++) {
        want(symbols, i);
        add_place(SG(StrStr)(text, wanted));
    }
    add_text(" si:");
    for (i = 0; i < WANTED; i++) {
        want(symbols, i);
        add_place(SG(StrStrI)(text, wanted));
    }
    add_text(" rN:");
    for (i = 0; i < WANTED; i++) {
        want(symbols, i);
        add_place(SG(StrRStrI)(text, NULL, wanted));
    }
    for (end = 0; end <= length; end++) {
        add_text(" r");
        add_dec(end);
        add(':');
        for (i = 0; i < WANTED; i++) {
            want(symbols, i);
            add_place(SG(StrRStrI)(text, text + end, wanted));
        }
    }
    flush();
}

void entry(void) {
    DWORD set;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("strgrid: start\r\n");
    for (set = 0; set < SET_COUNT; set++) {
        DWORD length;
        DWORD index = 0;
        for (length = 0; length <= LONGEST; length++) {
            DWORD count = 1u << (2u * length);
            DWORD k;
            for (k = 0; k < count; k++) {
                spell(text, SETS[set], length, k);
                row(set, index, length);
                index++;
            }
        }
    }
    spell(text, SETS[0], 1, 0);
    spell(wanted, SETS[0], 1, 0);
    SetLastError(MARK);
    add_text("null ");
    add_place(SG(StrStr)(NULL, wanted));
    add_place(SG(StrStr)(text, NULL));
    add_place(SG(StrStr)(NULL, NULL));
    add(' ');
    add_place(SG(StrStrI)(NULL, wanted));
    add_place(SG(StrStrI)(text, NULL));
    add_place(SG(StrStrI)(NULL, NULL));
    add(' ');
    add_place(SG(StrRStrI)(NULL, NULL, wanted));
    add_place(SG(StrRStrI)(text, NULL, NULL));
    add_place(SG(StrRStrI)(NULL, NULL, NULL));
    flush();
    put("strgrid: end\r\n");
    ExitProcess(42);
}

#endif
