/*
 * 一行の文字の大きさを DrawTextA で測る縦断シナリオ (user32 の DrawTextA の DT_CALCRECT)。体験版 b502b06fe9f1 (QLIE、Delphi の
 * TCustomLabel) は、見えないラベルの大きさを DrawTextA(DT_CALCRECT | DT_EXPANDTABS) で測る。
 *
 * フォントごと・文字列ごとに、DrawTextA の答え、最後のエラー、長方形の左上と、右と下から左上と GetTextExtentPoint32A の幅・高さを引いた残りを
 * 書く。大きさそのものはフォントで変わるので書かない。
 */
#include "out.h"
#include "gdi.h"
#include "paint.h"

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT int WINAPI DrawTextA(HDC dc, LPCSTR text, int count, RECT *rect, UINT format);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, LPCSTR text, int count, SIZE *size);
IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);

static void value(const char *name, DWORD number) {
    put(" ");
    put(name);
    put("=");
    put_hex(number);
}

static void one(HDC dc, const char *text, int count, UINT format, int left, int top, int right, int bottom) {
    RECT rect;
    SIZE size;
    int answer;
    DWORD error;
    int used = count < 0 ? (int)length(text) : count;
    rect.left = left;
    rect.top = top;
    rect.right = right;
    rect.bottom = bottom;
    SetLastError(1234u);
    answer = DrawTextA(dc, text, count, &rect, format);
    error = GetLastError();
    GetTextExtentPoint32A(dc, text, used, &size);
    put(" ");
    put_hex(format);
    value("height", (DWORD)(answer - size.cy));
    value("error", error);
    value("left", (DWORD)rect.left);
    value("top", (DWORD)rect.top);
    value("right", (DWORD)(rect.right - rect.left - size.cx));
    value("bottom", (DWORD)(rect.bottom - rect.top - size.cy));
    put("\r\n");
}

void entry(void) {
    static const int heights[] = {-12, -13, -13, 11};
    static const int weights[] = {400, 400, 700, 400};
    static const char *const names[] = {"MS PGothic", "MS Gothic", "MS PGothic", "MS Gothic"};
    HDC dc;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drawtext: start\r\n");
    dc = GetDC(NULL);
    for (i = 0; i < 4; i++) {
        HGDIOBJ font = CreateFontA(heights[i], 0, 0, 0, weights[i], 0, 0, 0, 128, 0, 0, 0, 0, names[i]);
        HGDIOBJ old = SelectObject(dc, font);
        put(names[i]);
        value("height", (DWORD)heights[i]);
        value("weight", (DWORD)weights[i]);
        put("\r\n");
        one(dc, " ", 1, 0x440, 0, 0, 65, 17);
        one(dc, "100 %", 5, 0x440, 0, 0, 18, 11);
        one(dc, "VoiceParam1_0", 13, 0x440, 0, 0, 30, 11);
        one(dc, "VoiceParam1_0", 13, 0x440, 0, 0, 0, 0);
        one(dc, "\x83\x74\x83\x48\x83\x93\x83\x67", 8, 0x440, 0, 0, 43, 13);
        one(dc, "moved", 5, 0x440, 7, 9, 3, 2);
        one(dc, "negative", 8, 0x440, -7, -9, 400, 200);
        one(dc, "to the end", -1, 0x440, 0, 0, 0, 0);
        one(dc, "part", 2, 0x440, 0, 0, 0, 0);
        SelectObject(dc, old);
        DeleteObject(font);
    }
    ReleaseDC(NULL, dc);
    put("drawtext: exit\r\n");
    ExitProcess(42);
}
