/*
 * 文字の種類の縦断シナリオ (kernel32 の GetStringTypeW)。MSVC6 の C 実行時ライブラリは起動 (_setmbcp の
 * setSBUpLow) で、GetStringTypeW(CT_CTYPE1, L"\0", 1) で W の関数が使えるかを確かめ、ANSI コードページの
 * 256 バイトを UTF-16 にして、その種類を引く。大文字・小文字の写しは guest/casemap.c。
 *
 * - c1.AAAA-BBBB=V・c2.・c3.: UTF-16 の一単位 0000..FFFF の CT_CTYPE1・CT_CTYPE2・CT_CTYPE3 の値が同じ範囲
 *   (256 単位ずつ一度に問う)。chunk.T.AAAA=R: 256 単位の問いの値が TRUE でない所。
 * - single.T.AAAA: 一単位ずつ問うと、256 単位ずつの値と違う所 (0000・3000・D800・FF00 の 256 単位)。
 * - gst.*: 関数の約束 (長さ -1・0・負、NULL、知らない種類、同じ入れ物)。
 *   各行の前に最後のエラーを 1234 にする。書かれなかった所は 0xEEEE のまま。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned short WORD;

IMPORT BOOL WINAPI GetStringTypeW(DWORD type, const WCHAR *text, int len, WORD *types);

#define MARK 1234u
#define FILLER 0xEEEEu
#define CHUNK 256u

static const char HEX[] = "0123456789abcdef";

static char row[256];
static DWORD at;

static void add(const char *text) {
    while (*text != 0 && at < sizeof(row) - 3) {
        row[at++] = *text++;
    }
}

static void add_hex(DWORD value, int digits) {
    int i;
    for (i = digits - 1; i >= 0 && at < sizeof(row) - 3; i--) {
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

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static WCHAR text[CHUNK + 8];
static WORD types[CHUNK + 8];

static void fill_text(DWORD first) {
    DWORD i;
    for (i = 0; i < CHUNK; i++) {
        text[i] = (WCHAR)(first + i);
    }
}

static void clear(WORD *p, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        p[i] = (WORD)FILLER;
    }
}

/* 種類 type の値の範囲を書く。 */
static void scan_type(const char *name, DWORD type) {
    DWORD first;
    DWORD start = 0;
    DWORD value = 0x10000u;
    for (first = 0; first < 0x10000u; first += CHUNK) {
        DWORD i;
        BOOL ok;
        fill_text(first);
        clear(types, CHUNK + 8);
        ok = GetStringTypeW(type, text, (int)CHUNK, types);
        if (ok != TRUE) {
            add("chunk.");
            add(name);
            add(".");
            add_hex(first, 4);
            add("=");
            add_hex((DWORD)ok, 8);
            flush();
        }
        for (i = 0; i < CHUNK; i++) {
            if (types[i] != value) {
                if (value != 0x10000u) {
                    add(name);
                    add(".");
                    add_hex(start, 4);
                    add("-");
                    add_hex(first + i - 1, 4);
                    add("=");
                    add_hex(value, 4);
                    flush();
                }
                start = first + i;
                value = types[i];
            }
        }
        if (types[CHUNK] != FILLER) {
            add("past.");
            add(name);
            add(".");
            add_hex(first, 4);
            add("=");
            add_hex(types[CHUNK], 4);
            flush();
        }
    }
    add(name);
    add(".");
    add_hex(start, 4);
    add("-ffff=");
    add_hex(value, 4);
    flush();
}

/* 一単位ずつ問うて 256 単位ずつの値と比べる。 */
static void single_type(const char *name, DWORD type, DWORD first) {
    DWORD i;
    fill_text(first);
    clear(types, CHUNK + 8);
    GetStringTypeW(type, text, (int)CHUNK, types);
    for (i = 0; i < CHUNK; i++) {
        WORD one = (WORD)FILLER;
        BOOL ok = GetStringTypeW(type, &text[i], 1, &one);
        if (ok != TRUE || one != types[i]) {
            add("single.");
            add(name);
            add(".");
            add_hex(first + i, 4);
            add("=");
            add_hex(one, 4);
            add(" ok=");
            add_hex((DWORD)ok, 1);
            flush();
        }
    }
}

static void show(const char *name, const WCHAR *p, DWORD n) {
    DWORD i;
    add(name);
    add("=");
    for (i = 0; i < n; i++) {
        if (i != 0) {
            add(" ");
        }
        add_hex(p[i], 4);
    }
    flush();
}

static const WCHAR NUL[1] = {0};

void entry(void) {
    WORD one;
    WCHAR abc[8];
    BOOL ok;
    DWORD i;
    static const DWORD TYPES[7] = {0, 3, 5, 6, 7, 8, 0x10};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ctype: start\r\n");

    /* C 実行時ライブラリの確かめ方 */
    SetLastError(MARK);
    one = (WORD)FILLER;
    ok = GetStringTypeW(1, NUL, 1, &one);
    result("gst.probe", (DWORD)ok);
    line("gst.probe.value", one);

    /* GetStringTypeW の約束 */
    abc[0] = 'A';
    abc[1] = 'b';
    abc[2] = 0;
    abc[3] = 'C';
    clear(types, 8);
    SetLastError(MARK);
    result("gst.minus1", (DWORD)GetStringTypeW(1, abc, -1, types));
    show("gst.minus1.types", types, 5);
    clear(types, 8);
    SetLastError(MARK);
    result("gst.zero", (DWORD)GetStringTypeW(1, abc, 0, types));
    show("gst.zero.types", types, 2);
    clear(types, 8);
    SetLastError(MARK);
    result("gst.minus2", (DWORD)GetStringTypeW(1, abc, -2, types));
    show("gst.minus2.types", types, 5);
    SetLastError(MARK);
    result("gst.null_text", (DWORD)GetStringTypeW(1, NULL, 2, types));
    SetLastError(MARK);
    result("gst.null_types", (DWORD)GetStringTypeW(1, abc, 2, NULL));
    for (i = 0; i < 7; i++) {
        clear(types, 8);
        SetLastError(MARK);
        add("gst.type.");
        add_hex(TYPES[i], 2);
        row[at] = 0;
        result(row, (DWORD)GetStringTypeW(TYPES[i], abc, 2, types));
        at = 0;
        add("gst.type.");
        add_hex(TYPES[i], 2);
        add(".types");
        row[at] = 0;
        {
            char name[32];
            DWORD k;
            for (k = 0; k <= at; k++) {
                name[k] = row[k];
            }
            at = 0;
            show(name, types, 2);
        }
    }
    {
        WORD same[4];
        same[0] = 'A';
        same[1] = 'b';
        same[2] = (WORD)FILLER;
        SetLastError(MARK);
        result("gst.same", (DWORD)GetStringTypeW(1, (const WCHAR *)same, 2, same));
        show("gst.same.types", (const WCHAR *)same, 3);
    }

    /* 表 */
    scan_type("c1", 1);
    scan_type("c2", 2);
    scan_type("c3", 4);
    single_type("c1", 1, 0x0000);
    single_type("c3", 4, 0x3000);
    single_type("c1", 1, 0xD800);
    single_type("c3", 4, 0xFF00);
    put("ctype: exit\r\n");
    ExitProcess(42);
}
