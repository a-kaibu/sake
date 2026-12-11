/* 逆転した楕円・矩形の実機測定 — 正規化されるか、空か。 */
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

static void dump(DWORD *dp, const char *tag) {
    int x;
    int y;
    put(tag);
    put("\r\n");
    for (y = 0; y < 16; y++) {
        put("  ");
        for (x = 0; x < 16; x++) {
            put(dp[(15 - y) * 16 + x] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    int i;
    HGDIOBJ whitepen;
    HGDIOBJ whitebrush;
    HGDIOBJ nullpen;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiinv: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    whitepen = CreatePen(0, 1, 0xffffff);
    whitebrush = CreateSolidBrush(0xffffff);
    nullpen = GetStockObject(8);
    SelectObject(dstdc, whitepen);
    SelectObject(dstdc, whitebrush);
    /* 水平逆転: (8,2)-(2,10) — 正規化なら (2,2)-(8,10) と同じ */
    for (i = 0; i < 16 * 16; i++) { dp[i] = 0; }
    Ellipse(dstdc, 8, 2, 2, 10);
    dump(dp, "hinv");
    /* 垂直逆転 */
    for (i = 0; i < 16 * 16; i++) { dp[i] = 0; }
    Ellipse(dstdc, 2, 10, 8, 2);
    dump(dp, "vinv");
    /* 両方逆転 */
    for (i = 0; i < 16 * 16; i++) { dp[i] = 0; }
    Ellipse(dstdc, 8, 10, 2, 2);
    dump(dp, "bothinv");
    /* 正規 (比較用) */
    for (i = 0; i < 16 * 16; i++) { dp[i] = 0; }
    Ellipse(dstdc, 2, 2, 8, 10);
    dump(dp, "normal");
    /* 幅 0 */
    for (i = 0; i < 16 * 16; i++) { dp[i] = 0; }
    Ellipse(dstdc, 4, 2, 4, 10);
    dump(dp, "zerow");
    /* null ペンで逆転 (塗りだけ) */
    SelectObject(dstdc, nullpen);
    for (i = 0; i < 16 * 16; i++) { dp[i] = 0; }
    Ellipse(dstdc, 8, 2, 2, 10);
    dump(dp, "hinvfill");
    put("gdiinv: end\r\n");
    ExitProcess(42);
}
