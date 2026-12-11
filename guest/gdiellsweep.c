/*
 * GDI の Ellipse の走査を幅と高さ 1..32 で縦断測定する。
 * 各サイズで枠だけ (NULL_BRUSH) と塗りだけ (NULL_PEN) の画素を grids で出す。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);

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

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    int i;
    int w;
    int h;
    int x;
    int y;
    HGDIOBJ nullbrush;
    HGDIOBJ nullpen;
    HGDIOBJ whitepen;
    HGDIOBJ whitebrush;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiellsweep: start\r\n");
    dstbmp = dib32(42, 42, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    nullbrush = GetStockObject(5);   /* NULL_BRUSH */
    nullpen = GetStockObject(8);     /* NULL_PEN */
    whitepen = CreatePen(0, 1, 0xffffff);
    whitebrush = CreateSolidBrush(0xffffff);
    for (w = 1; w <= 40; w++) {
        for (h = 1; h <= 40; h++) {
            /* 枠: 白いペン + NULL ブラシ */
            for (i = 0; i < 42 * 42; i++) {
                dp[i] = 0;
            }
            SelectObject(dstdc, whitepen);
            SelectObject(dstdc, nullbrush);
            Ellipse(dstdc, 1, 1, 1 + w, 1 + h);
            put("fr");
            put_hex((DWORD)w);
            put(" ");
            put_hex((DWORD)h);
            put("\r\n");
            for (y = 1; y <= h; y++) {
                put("  ");
                for (x = 1; x <= w; x++) {
                    put(dp[(41 - y) * 42 + x] != 0 ? "x" : ".");
                }
                put("\r\n");
            }
            /* 塗り: NULL ペン + 白いブラシ */
            for (i = 0; i < 42 * 42; i++) {
                dp[i] = 0;
            }
            SelectObject(dstdc, nullpen);
            SelectObject(dstdc, whitebrush);
            Ellipse(dstdc, 1, 1, 1 + w, 1 + h);
            put("fi");
            put_hex((DWORD)w);
            put(" ");
            put_hex((DWORD)h);
            put("\r\n");
            for (y = 1; y <= h; y++) {
                put("  ");
                for (x = 1; x <= w; x++) {
                    put(dp[(41 - y) * 42 + x] != 0 ? "x" : ".");
                }
                put("\r\n");
            }
            /* ペンありの塗り: 白いペン + 白いブラシ — 枠込みの塗りの区間 */
            for (i = 0; i < 42 * 42; i++) {
                dp[i] = 0;
            }
            SelectObject(dstdc, whitepen);
            SelectObject(dstdc, whitebrush);
            Ellipse(dstdc, 1, 1, 1 + w, 1 + h);
            put("bo");
            put_hex((DWORD)w);
            put(" ");
            put_hex((DWORD)h);
            put("\r\n");
            for (y = 1; y <= h; y++) {
                put("  ");
                for (x = 1; x <= w; x++) {
                    put(dp[(41 - y) * 42 + x] != 0 ? "x" : ".");
                }
                put("\r\n");
            }
        }
    }
    put("gdiellsweep: end\r\n");
    ExitProcess(42);
}
