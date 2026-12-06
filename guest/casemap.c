/*
 * 大文字・小文字の写しの縦断シナリオ (kernel32 の LCMapStringW)。MSVC6 の C 実行時ライブラリは起動 (_setmbcp の
 * setSBUpLow) で、LCMapStringW(0, LCMAP_LOWERCASE, L"\0", 1, NULL, 0) で W の関数が使えるかを確かめ、ANSI コード
 * ページの 256 バイトを UTF-16 にして小文字・大文字を引く。文字の種類は guest/ctype.c。
 *
 * - lcm.*: 関数の約束 (長さ -1・0・負、NULL、知らないフラグ・ロケール、足りない入れ物、同じ入れ物)。
 *   各行の前に最後のエラーを 1234 にする。書かれなかった所は 0xEEEE のまま。
 * - lower.AAAA=BBBB・upper.: LCMapStringW(0x411, LCMAP_LOWERCASE・LCMAP_UPPERCASE) で変わる単位 (256 単位ずつ)。
 *   lowerlen.AAAA=N・upperlen.: 値が 256 でない所。
 * - locale.L.lower.AAAA=BBBB・locale.L.upper.: ロケール L (0・0x400・0x409・0x800) が 0x411 と違う単位。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;

IMPORT int WINAPI LCMapStringW(DWORD locale, DWORD flags, const WCHAR *text, int len, WCHAR *dest, int dest_len);

#define MARK 1234u
#define FILLER 0xEEEEu
#define LCMAP_LOWERCASE 0x100u
#define LCMAP_UPPERCASE 0x200u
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
static WCHAR mapped[CHUNK + 8];
static WCHAR base[CHUNK + 8];

static void fill_text(DWORD first) {
    DWORD i;
    for (i = 0; i < CHUNK; i++) {
        text[i] = (WCHAR)(first + i);
    }
}

static void clear(WCHAR *p, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        p[i] = (WCHAR)FILLER;
    }
}

/* 種類 type の値の範囲を書く。 */
/* LCMapStringW(0x411, flags) を 256 単位ずつ問うて変わる単位を書き、同じ 256 単位を各ロケールで問うて 0x411 と違う単位を書く。 */
static void scan_map(const char *name, DWORD flags) {
    static const DWORD LOCALES[4] = {0, 0x400, 0x409, 0x800};
    DWORD first;
    for (first = 0; first < 0x10000u; first += CHUNK) {
        DWORD i;
        DWORD l;
        int n;
        fill_text(first);
        clear(base, CHUNK + 8);
        n = LCMapStringW(0x411u, flags, text, (int)CHUNK, base, (int)CHUNK);
        if (n != (int)CHUNK) {
            add(name);
            add("len.");
            add_hex(first, 4);
            add("=");
            add_hex((DWORD)n, 8);
            flush();
        }
        for (i = 0; i < CHUNK; i++) {
            if (base[i] != text[i]) {
                add(name);
                add(".");
                add_hex(first + i, 4);
                add("=");
                add_hex(base[i], 4);
                flush();
            }
        }
        for (l = 0; l < 4; l++) {
            clear(mapped, CHUNK + 8);
            n = LCMapStringW(LOCALES[l], flags, text, (int)CHUNK, mapped, (int)CHUNK);
            for (i = 0; i < CHUNK; i++) {
                if (n != (int)CHUNK || mapped[i] != base[i]) {
                    add("locale.");
                    add_hex(LOCALES[l], 4);
                    add(".");
                    add(name);
                    add(".");
                    add_hex(first + i, 4);
                    add("=");
                    add_hex(mapped[i], 4);
                    flush();
                }
            }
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
    WCHAR abc[8];
    WCHAR dest[8];
    DWORD i;
    static const DWORD FLAGS[2] = {0, 0x80000000u};
    static const DWORD MIXED[1] = {0x100};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("casemap: start\r\n");

    /* C 実行時ライブラリの確かめ方 */
    SetLastError(MARK);
    result("lcm.probe", (DWORD)LCMapStringW(0, LCMAP_LOWERCASE, NUL, 1, NULL, 0));
    abc[0] = 'A';
    abc[1] = 'b';
    abc[2] = 0;
    abc[3] = 'C';

    /* LCMapStringW の約束 */
    SetLastError(MARK);
    result("lcm.size", (DWORD)LCMapStringW(0x411, LCMAP_LOWERCASE, abc, 2, NULL, 0));
    SetLastError(MARK);
    result("lcm.size_minus1", (DWORD)LCMapStringW(0x411, LCMAP_LOWERCASE, abc, -1, NULL, 0));
    clear(dest, 8);
    SetLastError(MARK);
    result("lcm.minus1", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, abc, -1, dest, 8));
    show("lcm.minus1.dest", dest, 5);
    clear(dest, 8);
    SetLastError(MARK);
    result("lcm.short", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, abc, 2, dest, 1));
    show("lcm.short.dest", dest, 3);
    clear(dest, 8);
    SetLastError(MARK);
    result("lcm.short_minus1", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, abc, -1, dest, 2));
    show("lcm.short_minus1.dest", dest, 4);
    SetLastError(MARK);
    result("lcm.zero", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, abc, 0, dest, 8));
    clear(dest, 8);
    SetLastError(MARK);
    result("lcm.minus2", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, abc, -2, dest, 8));
    show("lcm.minus2.dest", dest, 5);
    SetLastError(MARK);
    result("lcm.null_text", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, NULL, 2, dest, 8));
    SetLastError(MARK);
    result("lcm.null_dest", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, abc, 2, NULL, 8));
    SetLastError(MARK);
    result("lcm.negative_dest", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, abc, 2, dest, -1));
    for (i = 0; i < 2; i++) {
        clear(dest, 8);
        SetLastError(MARK);
        add("lcm.flags.");
        add_hex(FLAGS[i], 8);
        row[at] = 0;
        at = 0;
        {
            char name[32];
            DWORD k;
            for (k = 0; k < 32; k++) {
                name[k] = row[k];
            }
            result(name, (DWORD)LCMapStringW(0x411, FLAGS[i], abc, 2, dest, 8));
            name[k = 0] = 0;
            add("lcm.flags.");
            add_hex(FLAGS[i], 8);
            add(".dest");
            row[at] = 0;
            for (k = 0; k <= at; k++) {
                name[k] = row[k];
            }
            at = 0;
            show(name, dest, 3);
        }
    }
    {
        WCHAR mixed[4];
        mixed[0] = 'a';
        mixed[1] = 'B';
        mixed[2] = 0x00e9;
        mixed[3] = 0x00c9;
        for (i = 0; i < 1; i++) {
            char name[40];
            DWORD k;
            clear(dest, 8);
            SetLastError(MARK);
            add("lcm.mixed.");
            add_hex(MIXED[i], 8);
            row[at] = 0;
            for (k = 0; k <= at; k++) {
                name[k] = row[k];
            }
            at = 0;
            result(name, (DWORD)LCMapStringW(0x411, MIXED[i], mixed, 4, dest, 8));
            name[k - 1] = '.';
            name[k] = 'd';
            name[k + 1] = 0;
            show(name, dest, 5);
            SetLastError(MARK);
            name[k] = 's';
            result(name, (DWORD)LCMapStringW(0x411, MIXED[i], mixed, 4, NULL, 0));
        }
    }
    SetLastError(MARK);
    result("lcm.bad_locale", (DWORD)LCMapStringW(0x12345, LCMAP_UPPERCASE, abc, 2, dest, 8));
    SetLastError(MARK);
    result("lcm.bad_locale_size", (DWORD)LCMapStringW(0x12345, LCMAP_UPPERCASE, abc, 2, NULL, 0));
    {
        WCHAR same[4];
        same[0] = 'A';
        same[1] = 'b';
        same[2] = (WCHAR)FILLER;
        SetLastError(MARK);
        result("lcm.same", (DWORD)LCMapStringW(0x411, LCMAP_UPPERCASE, same, 2, same, 4));
        show("lcm.same.dest", same, 3);
    }

    /* 表 */
    scan_map("lower", LCMAP_LOWERCASE);
    scan_map("upper", LCMAP_UPPERCASE);
    put("casemap: exit\r\n");
    ExitProcess(42);
}
