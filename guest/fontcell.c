/*
 * 正の lfHeight (行の高さ) の機械のフォントの GetTextMetricsW。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *metrics);

void entry(void) {
    static const char *const faces[] = {"Microsoft Sans Serif", "Verdana", "Segoe UI"};
    HDC dc;
    int f, h, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    for (f = 0; f < 3; f++) {
        for (h = 12; h <= 120; h++) {
            DWORD metrics[15];
            SelectObject(dc, CreateFontA(h, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 4, 0, faces[f]));
            for (i = 0; i < 15; i++) {
                metrics[i] = 0;
            }
            GetTextMetricsW(dc, metrics);
            put_hex((DWORD)f);
            put(" ");
            put_hex((DWORD)h);
            for (i = 0; i < 15; i++) {
                put(" ");
                put_hex(metrics[i]);
            }
            put("\r\n");
        }
    }
    ExitProcess(42);
}
