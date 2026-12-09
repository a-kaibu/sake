/*
 * GDI の Ellipse の縦断シナリオ: 楕円の枠と中の画素の選び方を制御した入力で測る。
 * 中を塗らないブラシ (NULL_BRUSH = 5) で枠だけ、白いブラシで塗りつぶしも。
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

static void dump(DWORD *dp, int x0, int y0, int x1, int y1, int tag) {
    int x;
    int y;
    for (y = y0; y <= y1; y++) {
        put("e");
        put_hex((DWORD)tag);
        put_hex((DWORD)y);
        put(" ");
        for (x = x0; x <= x1; x++) {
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
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdicurve: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    /* 白いペン・中は塗らないブラシ (NULL_BRUSH = 5) で枠だけ */
    SelectObject(dstdc, CreatePen(0, 1, 0x00FFFFFFu));
    SelectObject(dstdc, GetStockObject(5));
    /* 小さい楕円 (2,2)-(9,7): 幅 7 高さ 5 */
    ret = (DWORD)Ellipse(dstdc, 2, 2, 9, 7);
    line("ellipse", ret);
    dump(dp, 1, 1, 10, 8, 0);
    /* 円 (1,9)-(8,16): 幅 7 高さ 7 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)Ellipse(dstdc, 1, 9, 8, 16);
    line("circle", ret);
    dump(dp, 0, 8, 9, 15, 1);
    /* 塗りつぶし: 白いブラシで (10,1)-(15,6) */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    SelectObject(dstdc, GetStockObject(0));
    ret = (DWORD)Ellipse(dstdc, 10, 1, 15, 6);
    line("filled", ret);
    dump(dp, 9, 0, 15, 7, 2);
    /* 検査 */
    ret = (DWORD)Ellipse(NULL, 1, 1, 5, 5);
    line("null.dc", ret);
    ret = (DWORD)Ellipse(dstdc, 5, 5, 5, 5);
    line("zero", ret);
    put("gdicurve: end\r\n");
    ExitProcess(42);
}
