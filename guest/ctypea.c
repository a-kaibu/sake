/*
 * バイトの文字の種類と大文字・小文字の写し (kernel32 の GetStringTypeA・LCMapStringA)。Borland C++ Builder の C 実行時
 * ライブラリは起動で、先のバイトを空白に替えた 256 バイトを GetStringTypeA(0x411, CT_CTYPE1, …, 256, …) と
 * LCMapStringA(0x411, LCMAP_LOWERCASE / LCMAP_UPPERCASE, …, 256, …, 256) に渡す。
 *
 * - LLLL.T.b=V…: 地域 LLLL で一バイトずつ問うた種類 T (16 個ずつ)。書かれなかった所は eeee。
 * - LLLL.T.all・LLLL.T.spaced: 256 バイトを一度に問うた答えと並び (前は 0 から 255 のまま、後は 932 の先のバイトを空白に
 *   したもの)。
 * - LLLL.low.*・LLLL.up.*: 同じ入れ物の写し。
 * - call.*: 長さ・NULL・足りない入れ物・知らない種類と旗。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

typedef unsigned short WORD;
typedef unsigned char BYTE;

IMPORT BOOL WINAPI GetStringTypeA(DWORD locale, DWORD type, const BYTE *text, int len, WORD *types);
IMPORT int WINAPI LCMapStringA(DWORD locale, DWORD flags, const BYTE *text, int len, BYTE *dest, int size);

#define MARK 1234u
#define LCMAP_LOWERCASE 0x0100u
#define LCMAP_UPPERCASE 0x0200u

static const char HEX[] = "0123456789abcdef";
static char row[1024];
static DWORD at;
static WORD types[300];
static BYTE dest[600];
static BYTE every[256];
static BYTE spaced[256];

static void add(const char *text) {
    while (*text != 0) {
        row[at++] = *text++;
    }
}
static void add_hex(DWORD value, int digits) {
    int i;
    for (i = digits - 1; i >= 0; i--) {
        row[at++] = HEX[(value >> (4 * i)) & 0xFu];
    }
}
static void flush(void) {
    row[at++] = '\r';
    row[at++] = '\n';
    row[at] = 0;
    put(row);
    at = 0;
}
static void clear(void) {
    int i;
    for (i = 0; i < 300; i++) {
        types[i] = 0xEEEEu;
    }
    for (i = 0; i < 600; i++) {
        dest[i] = 0xEEu;
    }
    SetLastError(MARK);
}
static void name(DWORD locale, const char *text) {
    add_hex(locale, 4);
    add(text);
}
static void answer(DWORD got) {
    DWORD error = GetLastError();
    add(" returned=0x");
    add_hex(got, 8);
    add(" error=0x");
    add_hex(error, 8);
}

static void show_types(DWORD locale, DWORD type, const char *kind, const BYTE *text, int len) {
    DWORD got;
    int i;
    clear();
    got = (DWORD)GetStringTypeA(locale, type, text, len, types);
    name(locale, ".");
    add_hex(type, 1);
    add(kind);
    answer(got);
    flush();
    for (i = 0; i < 272; i++) {
        if (i % 16 == 0) {
            name(locale, ".");
            add_hex(type, 1);
            add(kind);
            add(".");
            add_hex((DWORD)i, 3);
            add("=");
        }
        add_hex(types[i], 4);
        if (i % 16 == 15) {
            flush();
        }
    }
}

static void single_types(DWORD locale, DWORD type) {
    int i;
    for (i = 0; i < 256; i++) {
        DWORD got;
        if (i % 16 == 0) {
            name(locale, ".");
            add_hex(type, 1);
            add(".");
            add_hex((DWORD)i, 2);
            add("=");
        }
        clear();
        got = (DWORD)GetStringTypeA(locale, type, every + i, 1, types);
        add_hex(types[0], 4);
        if (got != 1 || GetLastError() != MARK || types[1] != 0xEEEEu) {
            add("!");
        }
        if (i % 16 == 15) {
            flush();
        }
    }
}

static void show_map(DWORD locale, DWORD flags, const char *kind, const BYTE *text, int len, int size) {
    DWORD got;
    int i;
    clear();
    got = (DWORD)LCMapStringA(locale, flags, text, len, dest, size);
    name(locale, kind);
    answer(got);
    flush();
    for (i = 0; i < 288; i++) {
        if (i % 32 == 0) {
            name(locale, kind);
            add(".");
            add_hex((DWORD)i, 3);
            add("=");
        }
        add_hex(dest[i], 2);
        if (i % 32 == 31) {
            flush();
        }
    }
}

static void single_map(DWORD locale, DWORD flags, const char *kind) {
    int i;
    for (i = 0; i < 256; i++) {
        DWORD got;
        if (i % 32 == 0) {
            name(locale, kind);
            add(".b");
            add_hex((DWORD)i, 2);
            add("=");
        }
        clear();
        got = (DWORD)LCMapStringA(locale, flags, every + i, 1, dest, 16);
        add_hex(dest[0], 2);
        if (got != 1 || GetLastError() != MARK || dest[1] != 0xEEu) {
            add("!");
        }
        if (i % 32 == 31) {
            flush();
        }
    }
}

static void call(const char *text, DWORD got) {
    add("call.");
    add(text);
    answer(got);
    add(" first=");
    add_hex(types[0], 4);
    add(",");
    add_hex(types[1], 4);
    add(" dest=");
    add_hex(dest[0], 2);
    add_hex(dest[1], 2);
    add_hex(dest[2], 2);
    add_hex(dest[3], 2);
    flush();
}

void entry(void) {
    static const DWORD locales[] = {0x0411u, 0x0409u};
    static const BYTE wide_text[] = {0x82u, 0x60u, 0x82u, 0x81u, 'a', 'B', 0xB1u, 0};
    int i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ctypea: start\r\n");
    for (i = 0; i < 256; i++) {
        every[i] = (BYTE)i;
        spaced[i] = (BYTE)(((i >= 0x81 && i <= 0x9F) || (i >= 0xE0 && i <= 0xFC)) ? ' ' : i);
    }
    for (k = 0; k < 2; k++) {
        DWORD locale = locales[k];
        DWORD type;
        for (type = 1; type <= 4; type += type) {
            single_types(locale, type);
        }
        show_types(locale, 1, ".all", every, 256);
        show_types(locale, 1, ".spaced", spaced, 256);
        single_map(locale, LCMAP_LOWERCASE, ".low");
        single_map(locale, LCMAP_UPPERCASE, ".up");
        show_map(locale, LCMAP_LOWERCASE, ".low.all", every, 256, 600);
        show_map(locale, LCMAP_LOWERCASE, ".low.spaced", spaced, 256, 256);
        show_map(locale, LCMAP_UPPERCASE, ".up.all", every, 256, 600);
        show_map(locale, LCMAP_UPPERCASE, ".up.spaced", spaced, 256, 256);
    }
    clear();
    call("type.wide", (DWORD)GetStringTypeA(0x0411u, 1, wide_text, 7, types));
    clear();
    call("type.minus1", (DWORD)GetStringTypeA(0x0411u, 1, wide_text, -1, types));
    clear();
    call("type.zero", (DWORD)GetStringTypeA(0x0411u, 1, wide_text, 0, types));
    clear();
    call("type.null", (DWORD)GetStringTypeA(0x0411u, 1, NULL, 4, types));
    clear();
    call("type.null_out", (DWORD)GetStringTypeA(0x0411u, 1, wide_text, 4, NULL));
    clear();
    call("type.kind0", (DWORD)GetStringTypeA(0x0411u, 0, wide_text, 4, types));
    clear();
    call("type.kind3", (DWORD)GetStringTypeA(0x0411u, 3, wide_text, 4, types));
    clear();
    call("type.locale0", (DWORD)GetStringTypeA(0, 1, (const BYTE *)"a1", 2, types));
    clear();
    call("type.badlocale", (DWORD)GetStringTypeA(0x7777u, 1, (const BYTE *)"a1", 2, types));
    clear();
    call("map.wide", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE, wide_text, 7, dest, 16));
    clear();
    call("map.minus1", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE, wide_text, -1, dest, 16));
    clear();
    call("map.count", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE, wide_text, 7, NULL, 0));
    clear();
    call("map.short", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE, wide_text, 7, dest, 3));
    clear();
    call("map.short_ascii", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE, (const BYTE *)"ABCD", 4, dest, 2));
    clear();
    call("map.zero", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE, wide_text, 0, dest, 16));
    clear();
    call("map.null", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE, NULL, 4, dest, 16));
    clear();
    call("map.flags0", (DWORD)LCMapStringA(0x0411u, 0, wide_text, 4, dest, 16));
    clear();
    call("map.both", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE | LCMAP_UPPERCASE, wide_text, 4, dest, 16));
    clear();
    call("map.badlocale", (DWORD)LCMapStringA(0x7777u, LCMAP_LOWERCASE, (const BYTE *)"AB", 2, dest, 16));
    clear();
    dest[0] = 'A';
    dest[1] = 'B';
    call("map.inplace", (DWORD)LCMapStringA(0x0411u, LCMAP_LOWERCASE, dest, 2, dest, 2));
    put("ctypea: end\r\n");
    ExitProcess(42);
}
