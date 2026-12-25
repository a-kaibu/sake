/*
 * DrawTextW が大きさだけを測る旗 (0x540) で、日本語の文字の幅を答える縦断シナリオ。体験版 c02c の Inno Setup の子 trial.tmp は、
 * 文字セット 1 (DEFAULT_CHARSET) の "MS Sans Serif" と "ＭＳ Ｐゴシック" でラベルを測る。"MS Sans Serif" は日本語の字を持たず、
 * Windows は字を結んだ他の書体から借りる。
 *
 * 書体ごとに、CP932 の半角カナと二バイトの全ての文字 (第一バイト 0x85-0x87 と 0xEB 以上を除く) を UTF-16 にして一文字ずつ測り、
 * 第一バイトごとに幅の並びを「幅*続く数」で書く。対応の無い組は飛ばす。混ざった文と、文の高さも書く。
 */
#include "paint.h"
#include "out.h"

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *font);
IMPORT int WINAPI DrawTextW(HDC dc, const unsigned short *text, int count, RECT *rect, UINT flags);
IMPORT int WINAPI MultiByteToWideChar(DWORD cp, DWORD flags, LPCSTR text, int text_len, unsigned short *wide, int wide_len);

#define MARK 1234u
#define ERR_INVALID_CHARS 8u

static char row[4096];
static int row_at;
static DWORD run_width;
static DWORD run_height;
static DWORD run_count;

static void add(char c) {
    if (row_at < (int)sizeof(row) - 1) {
        row[row_at++] = c;
        row[row_at] = 0;
    }
}

static void add_number(DWORD value) {
    char digits[10];
    int n = 0;
    do {
        digits[n++] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    while (n > 0) {
        add(digits[--n]);
    }
}

static void flush_run(void) {
    if (run_count == 0) {
        return;
    }
    add(' ');
    add_number(run_width);
    add('/');
    add_number(run_height);
    add('*');
    add_number(run_count);
    run_count = 0;
}

static void measured(DWORD width, DWORD height) {
    if (run_count != 0 && (run_width != width || run_height != height)) {
        flush_run();
    }
    run_width = width;
    run_height = height;
    run_count++;
}

static void one(HDC dc, const char *text, int count) {
    unsigned short wide[2];
    RECT rect = {0, 0, 0, 0};
    if (MultiByteToWideChar(932, ERR_INVALID_CHARS, text, count, wide, 2) != 1) {
        return;
    }
    DrawTextW(dc, wide, 1, &rect, 0x540u);
    measured((DWORD)rect.right, (DWORD)rect.bottom);
}

static void end_row(const char *name, DWORD lead) {
    flush_run();
    put(name);
    put_hex(lead);
    put(row);
    put("\r\n");
    row_at = 0;
    row[0] = 0;
}

static void all(HDC dc) {
    char text[2];
    int lead;
    int trail;
    row_at = 0;
    row[0] = 0;
    for (lead = 0xA1; lead <= 0xDF; lead++) {
        text[0] = (char)lead;
        one(dc, text, 1);
    }
    end_row("kana ", 0);
    for (lead = 0x81; lead <= 0xEA; lead++) {
        if ((lead >= 0x85 && lead <= 0x87) || (lead >= 0xA0 && lead <= 0xDF)) {
            continue;
        }
        for (trail = 0x40; trail <= 0xFC; trail++) {
            text[0] = (char)lead;
            text[1] = (char)trail;
            one(dc, text, 2);
        }
        end_row("lead ", (DWORD)lead);
    }
}

static void draw(HDC dc, const char *name, const unsigned short *text, int count) {
    RECT rect = {0, 0, 0, 0};
    DWORD got;
    DWORD error;
    SetLastError(MARK);
    got = (DWORD)DrawTextW(dc, text, count, &rect, 0x540u);
    error = GetLastError();
    put(name);
    put_hex(got);
    put(" ");
    put_hex((DWORD)rect.right);
    put(" ");
    put_hex((DWORD)rect.bottom);
    put(" ");
    put_hex(error);
    put("\r\n");
}

static void font(HDC dc, const char *name, const char *face, int height, int weight) {
    /* "セットアップ - 体験版"、"戻る(&B) <"、"ｶﾅa漢b字"、"あ<TAB>い<LF>うえ" */
    static const unsigned short TITLE[] = {0x30BB, 0x30C3, 0x30C8, 0x30A2, 0x30C3, 0x30D7, ' ', '-', ' ', 0x4F53, 0x9A13, 0x7248};
    static const unsigned short BACK[] = {0x623B, 0x308B, '(', '&', 'B', ')', ' ', '<'};
    static const unsigned short MIXED[] = {0xFF76, 0xFF85, 'a', 0x6F22, 'b', 0x5B57};
    static const unsigned short LINES[] = {0x3042, 9, 0x3044, 10, 0x3046, 0x3048};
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
    draw(dc, "title ", TITLE, 12);
    draw(dc, "back ", BACK, 8);
    draw(dc, "mixed ", MIXED, 6);
    draw(dc, "lines ", LINES, 6);
    all(dc);
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    static const char GOTHIC[] = "\x82\x6C\x82\x72 \x82\x6F\x83\x53\x83\x56\x83\x62\x83\x4E";
    HDC screen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("linkdraw: start\r\n");
    screen = GetDC(NULL);
    font(screen, "sans.11", "MS Sans Serif", -11, 0x190);
    font(screen, "gothic.11", GOTHIC, -11, 0x190);
    font(screen, "gothic.12", GOTHIC, -12, 0x190);
    font(screen, "gothic.12.bold", GOTHIC, -12, 0x2BC);
    font(screen, "gothic.16", GOTHIC, -16, 0x190);
    ReleaseDC(NULL, screen);
    put("linkdraw: end\r\n");
    ExitProcess(42);
}
