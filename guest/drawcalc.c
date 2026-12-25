/*
 * DrawTextW が大きさだけを測る旗 (DT_CALCRECT) で長方形をどう書き換えるかの縦断シナリオ。Delphi のラベルは測る前の長方形を
 * ウィンドウの大きさのまま渡す (体験版 c02c の Inno Setup の子 trial.tmp)。
 *
 * 書体ごと・旗 0x540 (DT_CALCRECT | DT_NOCLIP | DT_EXPANDTABS) と 0xD40 (それに DT_NOPREFIX) ごと・初めの長方形ごとに、文字列の
 * 答えと長方形を書く。各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "paint.h"
#include "out.h"

IMPORT HGDIOBJ WINAPI CreateFontIndirectA(const void *font);
IMPORT int WINAPI DrawTextW(HDC dc, const unsigned short *text, int count, RECT *rect, UINT flags);

#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void draw(HDC dc, const char *name, const unsigned short *text, int count, const RECT *from, UINT flags) {
    RECT rect = *from;
    DWORD got;
    DWORD error;
    SetLastError(MARK);
    got = (DWORD)DrawTextW(dc, text, count, &rect, flags);
    error = GetLastError();
    put_value(name, got);
    put_value(" left", (DWORD)rect.left);
    put_value(" top", (DWORD)rect.top);
    put_value(" right", (DWORD)rect.right);
    put_value(" bottom", (DWORD)rect.bottom);
    put_value(" error", error);
    put("\r\n");
}

static void measure(HDC dc) {
    static const unsigned short WORD[] = {'a', 'b', 0};
    static const unsigned short LINES[] = {'a', 10, 'b', 'c', 13, 10, 0};
    static const unsigned short CRLF[] = {13, 10};
    static const unsigned short LFCR[] = {'a', 10, 13, 'b'};
    static const unsigned short AMP[] = {'&', '&', '&'};
    static const unsigned short AMP_TAB[] = {'a', '&', 9, 'b'};
    static const unsigned short AMP_LINE[] = {'a', '&', 10, 'b'};
    static const unsigned short SPACES[] = {' ', ' ', 'a', ' ', ' '};
    static const unsigned short FULL[] = {'M', 'M', 'M', 'M', 'M', 9, 'a'};
    static const RECT FROM[] = {{0, 0, 0, 0}, {5, 7, 100, 50}, {100, 50, 5, 7}, {-20, -30, -10, -5}, {0, 0, 300, 0}};
    static const UINT FLAGS[] = {0x540u, 0xD40u};
    int f;
    int r;
    for (f = 0; f < 2; f++) {
        for (r = 0; r < 5; r++) {
            put_value("flags", FLAGS[f]);
            put_value(" from", (DWORD)r);
            put("\r\n");
            draw(dc, "word", WORD, -1, &FROM[r], FLAGS[f]);
            draw(dc, "word.one", WORD, 1, &FROM[r], FLAGS[f]);
            draw(dc, "lines", LINES, -1, &FROM[r], FLAGS[f]);
            draw(dc, "empty", &WORD[2], -1, &FROM[r], FLAGS[f]);
            draw(dc, "none", WORD, 0, &FROM[r], FLAGS[f]);
            draw(dc, "crlf", CRLF, 2, &FROM[r], FLAGS[f]);
            draw(dc, "lfcr", LFCR, 4, &FROM[r], FLAGS[f]);
            draw(dc, "amp", AMP, 3, &FROM[r], FLAGS[f]);
            draw(dc, "amp.tab", AMP_TAB, 4, &FROM[r], FLAGS[f]);
            draw(dc, "amp.line", AMP_LINE, 4, &FROM[r], FLAGS[f]);
            draw(dc, "spaces", SPACES, 5, &FROM[r], FLAGS[f]);
            draw(dc, "full", FULL, 7, &FROM[r], FLAGS[f]);
        }
    }
}

static void font(HDC dc, const char *name, const char *face, int height) {
    unsigned char logfont[60];
    HGDIOBJ made;
    HGDIOBJ old;
    int i;
    for (i = 0; i < 60; i++) {
        logfont[i] = 0;
    }
    *(LONG *)&logfont[0] = height;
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
    put("drawcalc: start\r\n");
    screen = GetDC(NULL);
    font(screen, "sans.11", "MS Sans Serif", -11);
    font(screen, "gothic.12", GOTHIC, -12);
    ReleaseDC(NULL, screen);
    put("drawcalc: end\r\n");
    ExitProcess(42);
}
