/* width 0 のペンの挙動 — 線と矩形の枠 (枠だけ見えるよう null ブラシ) */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *out);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);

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

static void dump(DWORD *dp, const char *tag, int w, int h) {
    int x;
    int y;
    put(tag);
    put("\r\n");
    for (y = 0; y < h; y++) {
        put("  ");
        for (x = 0; x < w; x++) {
            put(dp[(40 - 1 - y) * 40 + x] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    HGDIOBJ pen;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdipenw: start\r\n");
    dstbmp = dib32(40, 40, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    SelectObject(dstdc, GetStockObject(5));

    pen = CreatePen(0, 0, 0xffffff);
    SelectObject(dstdc, pen);
    for (i = 0; i < 40 * 40; i++) { dp[i] = 0; }
    MoveToEx(dstdc, 2, 2, NULL);
    LineTo(dstdc, 10, 2);
    dump(dp, "line-w0", 14, 6);

    pen = CreatePen(0, 1, 0xffffff);
    SelectObject(dstdc, pen);
    for (i = 0; i < 40 * 40; i++) { dp[i] = 0; }
    MoveToEx(dstdc, 2, 2, NULL);
    LineTo(dstdc, 10, 2);
    dump(dp, "line-w1", 14, 6);

    pen = CreatePen(0, 0, 0xffffff);
    SelectObject(dstdc, pen);
    for (i = 0; i < 40 * 40; i++) { dp[i] = 0; }
    Rectangle(dstdc, 2, 2, 8, 6);
    dump(dp, "rect-w0", 12, 9);

    pen = CreatePen(0, 1, 0xffffff);
    SelectObject(dstdc, pen);
    for (i = 0; i < 40 * 40; i++) { dp[i] = 0; }
    Rectangle(dstdc, 2, 2, 8, 6);
    dump(dp, "rect-w1", 12, 9);

    put("gdipenw: end\r\n");
    ExitProcess(42);
}
