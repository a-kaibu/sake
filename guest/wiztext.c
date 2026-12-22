/*
 * Delphi のフォームが字の並びの大きさを測る縦断シナリオ (gdi32 の GetTextExtentPointA・GetTextExtentPoint32A と、user32 の DrawTextW の
 * 大きさだけを測る旗 0x540 (DT_CALCRECT | DT_NOCLIP | DT_EXPANDTABS) と 0xD40 (それに DT_NOPREFIX))。体験版 c02c の Inno Setup の子
 * trial.tmp は、文字セット 1 (DEFAULT_CHARSET) の "MS Sans Serif" と "ＭＳ Ｐゴシック" でボタンの名前とラベルの大きさを測る。
 *
 * 書体ごとに、TEXTMETRICA の 53 バイト、文の大きさ、制御文字と印字できる ASCII の一文字ずつと、& ・タブ・改行・NUL の入った文の
 * DrawTextW の答えと長方形、CP932 の全ての文字の幅を書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "paint.h"
#include "out.h"

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *font);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *name);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPointA(HDC dc, LPCSTR text, int count, SIZE *size);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, LPCSTR text, int count, SIZE *size);
IMPORT int WINAPI DrawTextW(HDC dc, const unsigned short *text, int count, RECT *rect, UINT flags);

#define MARK 1234u

/* "セットアップ" (CP932) */
static const char SETUP_A[] = "\x83\x5A\x83\x62\x83\x67\x83\x41\x83\x62\x83\x76";
/* "キャンセル" (CP932)、"戻る(&B)" (CP932)、"はい(Y)"。 */
static const char CANCEL[] = "\x83\x4C\x83\x83\x83\x93\x83\x5A\x83\x8B";
static const char BACK[] = "\x96\xDF\x82\xE9(&B)";

static char row[512];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_error(void) {
    DWORD error = GetLastError();
    put_value(" error", error);
    put("\r\n");
}

static void extent(HDC dc, const char *name, BOOL newer, const char *text, int count) {
    SIZE size;
    DWORD got;
    size.cx = size.cy = -1;
    SetLastError(MARK);
    got = (DWORD)(newer ? GetTextExtentPoint32A(dc, text, count, &size) : GetTextExtentPointA(dc, text, count, &size));
    put_value(name, got);
    put_value(" cx", (DWORD)size.cx);
    put_value(" cy", (DWORD)size.cy);
    put_error();
}

static void draw(HDC dc, const char *name, const unsigned short *text, int count, int right, UINT flags) {
    RECT rect;
    DWORD got;
    rect.left = 0;
    rect.top = 0;
    rect.right = right;
    rect.bottom = 0;
    SetLastError(MARK);
    got = (DWORD)DrawTextW(dc, text, count, &rect, flags);
    put_value(name, got);
    put_value(" left", (DWORD)rect.left);
    put_value(" top", (DWORD)rect.top);
    put_value(" right", (DWORD)rect.right);
    put_value(" bottom", (DWORD)rect.bottom);
    put_error();
}


static void byte_hex(int at, LONG value) {
    static const char DIGITS[] = "0123456789abcdef";
    row[at] = DIGITS[(value >> 4) & 15];
    row[at + 1] = DIGITS[value & 15];
}

/* 一文字ずつの幅を 16 進の 2 桁で並べる: 半角のかな (0xA1..0xDF) と、CP932 の第一バイトごとの第二バイト 0x40..0xFC。 */
static void widths(HDC dc) {
    char text[2];
    SIZE size;
    int lead;
    int trail;
    int at = 0;
    for (lead = 0xA1; lead <= 0xDF; lead++) {
        text[0] = (char)lead;
        GetTextExtentPoint32A(dc, text, 1, &size);
        byte_hex(at, size.cx);
        at += 2;
    }
    row[at] = 0;
    put("kana=");
    put(row);
    put("\r\n");
    for (lead = 0x81; lead <= 0xFC; lead++) {
        if ((lead >= 0x85 && lead <= 0x87) || (lead >= 0xA0 && lead <= 0xDF) || lead > 0xEA) {
            continue;
        }
        at = 0;
        for (trail = 0x40; trail <= 0xFC; trail++) {
            text[0] = (char)lead;
            text[1] = (char)trail;
            size.cx = 0;
            GetTextExtentPoint32A(dc, text, 2, &size);
            byte_hex(at, size.cx);
            at += 2;
        }
        row[at] = 0;
        put_value("lead", (DWORD)lead);
        put(" ");
        put(row);
        put("\r\n");
    }
}

static void metrics(HDC dc) {
    unsigned char got[56];
    int i;
    SetLastError(MARK);
    put_value("metrics", (DWORD)GetTextMetricsA(dc, got));
    put_error();
    for (i = 0; i < 53; i++) {
        byte_hex(i * 2, got[i]);
    }
    row[106] = 0;
    put(row);
    put("\r\n");
}

static void measure(HDC dc) {
    static const unsigned short PREFIX[] = {'a', '&', 'b', '&', '&', 'c'};
    static const unsigned short TABS[] = {9, 'a', 9, 9, 'b'};
    static const unsigned short LINES[] = {'a', 10, 'b', 13, 'c', 13, 10, 13, 10};
    static const unsigned short ZERO[] = {'a', 'b', 0};
    static const UINT FLAGS[] = {0x540u, 0xD40u};
    unsigned short wide;
    int i;
    int f;
    metrics(dc);
    for (i = 0; i < 2; i++) {
        extent(dc, "setup", i, SETUP_A, 12);
        extent(dc, "cancel", i, CANCEL, 10);
        extent(dc, "back", i, BACK, 8);
        extent(dc, "half", i, SETUP_A, 11);
        extent(dc, "none", i, SETUP_A, 0);
    }
    for (f = 0; f < 2; f++) {
        put_value("flags", FLAGS[f]);
        put("\r\n");
        for (i = 1; i < 0x80; i++) {
            wide = (unsigned short)i;
            draw(dc, "draw", &wide, 1, 0, FLAGS[f]);
        }
        draw(dc, "draw.prefix", PREFIX, 6, 0, FLAGS[f]);
        draw(dc, "draw.tabs", TABS, 5, 0, FLAGS[f]);
        draw(dc, "draw.lines", LINES, 9, 0, FLAGS[f]);
        draw(dc, "draw.zero", ZERO, -1, 0, FLAGS[f]);
        draw(dc, "draw.empty", &ZERO[2], -1, 0, FLAGS[f]);
        draw(dc, "draw.none", ZERO, 0, 0, FLAGS[f]);
    }
    widths(dc);
}

static void font(HDC dc, const char *name, const char *face, int height, int weight) {
    unsigned char logfont[60];
    HGDIOBJ made;
    HGDIOBJ old;
    int i;
    for (i = 0; i < 60; i++) {
        logfont[i] = 0;
    }
    *(LONG *)&logfont[0] = height;
    *(LONG *)&logfont[16] = weight;
    logfont[23] = 1;
    for (i = 0; face[i] != 0; i++) {
        logfont[28 + i] = (unsigned char)face[i];
    }
    put(name);
    put("\r\n");
    made = CreateFontIndirectA(logfont);
    old = SelectObject(dc, made);
    measure(dc);
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    static const char GOTHIC[] = "\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E";
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wiztext: start\r\n");
    screen = GetDC(NULL);
    font(screen, "sans.11", "MS Sans Serif", -11, 0x190);
    font(screen, "gothic.11", GOTHIC, -11, 0x190);
    font(screen, "gothic.12", GOTHIC, -12, 0x190);
    font(screen, "gothic.12.bold", GOTHIC, -12, 0x2BC);
    font(screen, "gothic.16", GOTHIC, -16, 0x190);
    ReleaseDC(NULL, screen);
    put("wiztext: end\r\n");
    ExitProcess(42);
}
