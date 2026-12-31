/*
 * DrawTextExA・W と DRAWTEXTPARAMS (タブの長さ・左右の余白・描いた長さ・大きさの欄)。大きさを測る旗で呼び、答え、最後のエラー、
 * 長方形の四辺、書き戻された描いた長さを書く。
 */
#include "out.h"
#include "gdi.h"
#include "paint.h"

typedef struct {
    UINT size;
    int tab;
    int left;
    int right;
    UINT drawn;
} PARAMS;

IMPORT int WINAPI DrawTextExA(HDC dc, char *text, int count, RECT *rect, UINT format, PARAMS *params);
IMPORT int WINAPI DrawTextExW(HDC dc, unsigned short *text, int count, RECT *rect, UINT format, PARAMS *params);
IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);

static HDC dc;

static void value(const char *name, DWORD number) {
    put(" ");
    put(name);
    put("=");
    put_hex(number);
}

static void one(const char *label, const char *text, int count, UINT format, int width, int use, UINT size, int tab, int left, int right) {
    static char buffer[64];
    static unsigned short wide[64];
    int w;
    for (w = 0; w < 2; w++) {
        RECT rect;
        PARAMS params;
        int i, answer;
        DWORD error;
        for (i = 0; i < 63 && text[i] != 0; i++) {
            buffer[i] = text[i];
            wide[i] = (unsigned char)text[i];
        }
        buffer[i] = 0;
        wide[i] = 0;
        rect.left = 3;
        rect.top = 5;
        rect.right = 3 + width;
        rect.bottom = 40;
        params.size = size;
        params.tab = tab;
        params.left = left;
        params.right = right;
        params.drawn = 0x7777u;
        SetLastError(1234u);
        answer = w == 0 ? DrawTextExA(dc, buffer, count, &rect, format, use ? &params : NULL)
                        : DrawTextExW(dc, wide, count, &rect, format, use ? &params : NULL);
        error = GetLastError();
        put(label);
        put(w == 0 ? " A" : " W");
        value("answer", (DWORD)answer);
        value("error", error);
        value("left", (DWORD)rect.left);
        value("top", (DWORD)rect.top);
        value("right", (DWORD)rect.right);
        value("bottom", (DWORD)rect.bottom);
        value("drawn", params.drawn);
        put("\r\n");
    }
}

void entry(void) {
    HGDIOBJ font, old;
    out = GetStdHandle((DWORD)-11);
    dc = GetDC(NULL);
    font = CreateFontA(-13, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0, "MS Gothic");
    old = SelectObject(dc, font);
    one("null_params", "VoiceParam", -1, 0x440, 0, 0, 20, 0, 0, 0);
    one("plain", "VoiceParam", -1, 0x440, 0, 1, 20, 0, 0, 0);
    one("margins", "VoiceParam", -1, 0x440, 0, 1, 20, 0, 4, 7);
    one("negative_margins", "VoiceParam", -1, 0x440, 0, 1, 20, 0, -4, -7);
    one("count", "VoiceParam", 5, 0x440, 0, 1, 20, 0, 2, 0);
    one("tab_default", "a\tb", -1, 0x440, 0, 1, 20, 2, 0, 0);
    one("tabstop_2", "a\tb", -1, 0x4C0, 0, 1, 20, 2, 0, 0);
    one("tabstop_zero", "a\tb", -1, 0x4C0, 0, 1, 20, 0, 0, 0);
    one("tabstop_margin", "a\tb", -1, 0x4C0, 0, 1, 20, 3, 5, 0);
    one("size_0", "VoiceParam", -1, 0x440, 0, 1, 0, 0, 4, 7);
    one("size_16", "VoiceParam", -1, 0x440, 0, 1, 16, 0, 4, 7);
    one("size_24", "VoiceParam", -1, 0x440, 0, 1, 24, 0, 4, 7);
    one("wordbreak", "one two three four", -1, 0x450, 60, 1, 20, 0, 0, 0);
    one("wordbreak_margins", "one two three four", -1, 0x450, 60, 1, 20, 0, 6, 8);
    one("wordbreak_wide_margins", "one two", -1, 0x450, 20, 1, 20, 0, 15, 15);
    one("empty", "", -1, 0x440, 0, 1, 20, 0, 4, 7);
    one("zero_count", "abc", 0, 0x440, 0, 1, 20, 0, 4, 7);
    one("lines", "ab\r\ncde", -1, 0x440, 0, 1, 20, 0, 4, 7);
    SelectObject(dc, old);
    DeleteObject(font);
    ReleaseDC(NULL, dc);
    ExitProcess(42);
}
