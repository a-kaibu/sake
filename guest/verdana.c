/*
 * 名指しした Verdana の寸法・文字の形・文字の幅・文字列の長さを、文字のコードページが 1252 のプロセスで読むゲスト。
 */
#include "answer.h"
#include "gdi.h"

typedef unsigned short WCHAR;

IMPORT HGDIOBJ WINAPI CreateFontW(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const WCHAR *face);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *out);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *out);
IMPORT BOOL WINAPI GetCharWidth32W(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int count, void *size);
IMPORT int WINAPI GetTextFaceA(HDC dc, int count, char *out);

static const WCHAR NAME[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
static HDC dc;

static void sized(int height) {
    static BYTE metrics[60];
    static DWORD row[96];
    static WCHAR text[96];
    DWORD size[2];
    char face[32];
    HGDIOBJ font = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, NAME);
    HGDIOBJ old = SelectObject(dc, font);
    int i;
    words("# height", &height, 1);
    for (i = 0; i < 32; i++) face[i] = 0;
    ANSWER("face", GetTextFaceA(dc, 32, face));
    put(face);
    put("\r\n");
    ANSWER("metrics.a", GetTextMetricsA(dc, metrics));
    words(" tm", metrics, 14);
    for (i = 0; i < 60; i++) metrics[i] = 0;
    ANSWER("metrics.w", GetTextMetricsW(dc, metrics));
    words(" tm", metrics, 15);
    ANSWER("widths", GetCharWidth32W(dc, 32, 126, row));
    row[95] = 0;
    for (i = 0; i < 96; i += 16) words(" row", row + i, 16);
    for (i = 0; i < 95; i++) text[i] = (WCHAR)(32 + i);
    /* 長さを読んだ後の最後のエラーは、同じ呼び出しの並びでも実機の実行ごとに 0 のときと変わらないときがある (CI の Windows で両方を得た) ので、書かない。 */
    line("extent", (DWORD)GetTextExtentPoint32W(dc, text, 95, size));
    words(" size", size, 2);
    line("extent.pairs", (DWORD)GetTextExtentPoint32W(dc, text + 33, 2, size));
    words(" size", size, 2);
    SelectObject(dc, old);
    DeleteObject(font);
}

void entry(void) {
    static const int HEIGHTS[] = {-11, -8, -9, -10, -12, -13, -16, -24};
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    for (i = 0; i < 8; i++) sized(HEIGHTS[i]);
    ExitProcess(42);
}
