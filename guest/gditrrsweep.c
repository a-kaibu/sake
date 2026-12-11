/* RoundRect の角の走査を実機で測る — 角 1-40 x 1-40 を固定の大きい箱で掃引。
   角の形は箱に依存しない仮説と、クランプ規則も確かめる。 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int w, int h);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HGDIOBJ WINAPI CreateSolidBrush(DWORD color);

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

/* 白ペン NULL ブラシで枠だけを 100x100 に描き、左上の 45x45 を出す */
static void one(HDC dstdc, DWORD *dp, int cw, int ch) {
    int x;
    int y;
    int i;
    for (i = 0; i < 100 * 100; i++) { dp[i] = 0; }
    RoundRect(dstdc, 1, 1, 99, 99, cw, ch);
    put("rr,");
    put_hex((DWORD)cw);
    put(",");
    put_hex((DWORD)ch);
    put("\r\n");
    for (y = 0; y < 45; y++) {
        put("  ");
        for (x = 0; x < 45; x++) {
            put(dp[(99 - (y + 1)) * 100 + (x + 1)] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
    put("br\r\n");
    for (y = 0; y < 45; y++) {
        put("  ");
        for (x = 0; x < 45; x++) {
            put(dp[(99 - (99 - 44 + y - 1)) * 100 + (99 - 44 + x)] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    int cw;
    int ch;
    HGDIOBJ whitepen;
    HGDIOBJ nullbrush;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gditrrsweep: start\r\n");
    dstbmp = dib32(100, 100, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    whitepen = CreatePen(0, 1, 0xffffff);
    nullbrush = GetStockObject(5);
    SelectObject(dstdc, whitepen);
    SelectObject(dstdc, nullbrush);
    for (ch = 1; ch <= 40; ch++) {
        for (cw = 1; cw <= 40; cw++) {
            one(dstdc, dp, cw, ch);
        }
    }
    put("gditrrsweep: end\r\n");
    ExitProcess(42);
}
