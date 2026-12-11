/* RoundRect の重なり領域 (角が箱に収まらない) を、kikizake lines-32 の失敗ジオメトリで
   直接測定する。白ペン・赤ブラシ・黒背景で、枠 (白) を F・塗り (赤) を B・他を . として出す。
   COPY の既定 ROP2 なので順序に無関係に見えた通りが実機の答え。 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HGDIOBJ WINAPI CreateSolidBrush(DWORD color);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int w, int h);

static BITMAPINFO256 info;

static HBITMAP dib32(LONG width, LONG height, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = width;
    info.header.height = height;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = BI_RGB;
    info.header.size_image = 0;
    info.header.x_per_meter = 0;
    info.header.y_per_meter = 0;
    info.header.clr_used = 0;
    info.header.clr_important = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

static const int combos[][4] = {
    {1, 6, 5, 16},
    {1, 9, 2, 7},
    {1, 17, 19, 8},
    {2, 11, 1, 14},
    {2, 16, 2, 16},
    {2, 18, 13, 1},
    {3, 11, 16, 3},
    {4, 12, 5, 7},
    {4, 13, 13, 3},
    {5, 3, 11, 7},
    {6, 2, 11, 19},
    {6, 5, 9, 17},
    {6, 7, 8, 19},
    {7, 1, 12, 19},
    {7, 8, 7, 10},
    {7, 9, 16, 20},
    {7, 15, 12, 4},
    {7, 16, 6, 20},
    {8, 1, 20, 2},
    {8, 3, 7, 5},
    {8, 6, 12, 17},
    {8, 10, 13, 19},
    {10, 10, 8, 6},
    {11, 4, 8, 18},
    {12, 13, 10, 8},
    {12, 13, 13, 11},
    {14, 1, 1, 20},
    {14, 7, 9, 5},
    {14, 11, 7, 10},
    {14, 12, 19, 5},
    {15, 5, 20, 18},
    {16, 2, 19, 6},
    {18, 1, 12, 3},
    {18, 1, 15, 17}
};

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    int ci;
    int x;
    int y;
    HGDIOBJ pen;
    HGDIOBJ brush;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gditrrx: start\r\n");
    dstbmp = dib32(64, 64, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    pen = CreatePen(0, 1, 0x00ffffff);
    brush = CreateSolidBrush(0x000000ff);
    SelectObject(dstdc, pen);
    SelectObject(dstdc, brush);
    for (ci = 0; ci < (int)(sizeof(combos) / sizeof(combos[0])); ci++) {
        int w = combos[ci][0];
        int h = combos[ci][1];
        int cw = combos[ci][2];
        int ch = combos[ci][3];
        int i;
        for (i = 0; i < 64 * 64; i++) { dp[i] = 0; }
        RoundRect(dstdc, 2, 2, 2 + w, 2 + h, cw, ch);
        put("rx");
        put_hex((DWORD)w);
        put(" ");
        put_hex((DWORD)h);
        put(" ");
        put_hex((DWORD)cw);
        put(" ");
        put_hex((DWORD)ch);
        put("\r\n");
        for (y = 0; y < h + 4; y++) {
            put("  ");
            for (x = 0; x < w + 4; x++) {
                DWORD v = dp[(64 - 1 - y) * 64 + x] & 0xffffff;
                if (v == 0xffffff) {
                    put("F");
                } else if (v == 0x0000ff) {
                    put("B");
                } else if (v == 0) {
                    put(".");
                } else {
                    put("?");
                }
            }
            put("\r\n");
        }
    }
    put("gditrrx: end\r\n");
    ExitProcess(42);
}
