/* "MS Shell Dlg" と "Microsoft Sans Serif" の高さごとの寸法と字の画素を書くゲスト。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *text, int count);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int count, LONG *size);

#define WIDE 320
#define TALL 48
static DWORD *bits;

void entry(void) {
    static BITMAPINFOHEADER header = {40, WIDE, -TALL, 1, 32, 0, 0, 0, 0, 0, 0};
    static const int heights[] = {-6, -7, -8, -9, -10, -11, -12, -13, -14, -15, -16, -17, -18, -19, -20, -21, 11, 13, 16};
    static const char *const faces[] = {"MS Shell Dlg", "Microsoft Sans Serif"};
    void *memory;
    HDC dc;
    int h, f, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &header, 0, &memory, NULL, 0));
    bits = memory;
    for (h = 0; h < (int)(sizeof heights / sizeof heights[0]); h++) {
        for (f = 0; f < 2; f++) {
            LONG tm[16] = {0};
            LONG size[2] = {0, 0};
            DWORD sum = 2166136261u;
            SelectObject(dc, CreateFontA(heights[h], 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 0, 0, faces[f]));
            GetTextMetricsA(dc, tm);
            GetTextExtentPoint32A(dc, "ABCabc gjy 0123", 15, size);
            for (i = 0; i < WIDE * TALL; i++) {
                bits[i] = 0x00FFFFFF;
            }
            TextOutA(dc, 4, 4, "ABCabc gjy 0123", 15);
            for (i = 0; i < WIDE * TALL; i++) {
                if (bits[i] != 0x00FFFFFF) {
                    sum = (sum ^ (DWORD)i) * 16777619u;
                    sum = (sum ^ bits[i]) * 16777619u;
                }
            }
            put("height"); put_hex((DWORD)heights[h]);
            put("face"); put_hex((DWORD)f);
            for (i = 0; i < 8; i++) { put(" "); put_hex((DWORD)tm[i]); }
            put(" extent"); put_hex((DWORD)size[0]); put_hex((DWORD)size[1]);
            put(" pixels"); put_hex(sum);
            put("\n");
        }
    }
    ExitProcess(42);
}
