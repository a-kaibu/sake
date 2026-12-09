/*
 * GDI の Polygon の縦断シナリオ: 多角形の塗りの規則 (交互と巻き数) と枠の画素を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Polygon(HDC dc, const void *points, int count);
IMPORT int WINAPI SetPolyFillMode(HDC dc, int mode);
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

static void dump(DWORD *dp, int x0, int y0, int x1, int y1, int tag) {
    int x;
    int y;
    for (y = y0; y <= y1; y++) {
        put("p");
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
    static LONG tri[6];
    static LONG star[10];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdipoly: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    /* 白いペンとブラシ、枠だけ分かるように中は塗らない手も使う */
    SelectObject(dstdc, CreatePen(0, 1, 0x00FFFFFFu));
    SelectObject(dstdc, CreateSolidBrush(0x00FFFFFFu));
    /* 三角形 (2,2) (9,3) (4,7) */
    tri[0] = 2; tri[1] = 2; tri[2] = 9; tri[3] = 3; tri[4] = 4; tri[5] = 7;
    ret = (DWORD)Polygon(dstdc, tri, 3);
    line("tri", ret);
    dump(dp, 1, 1, 10, 8, 0);
    /* 自分と交わる五角形 (1,10) (8,14) (3,10) (8,10) (1,14): ALTERNATE と WINDING で違うか */
    star[0] = 1; star[1] = 10; star[2] = 8; star[3] = 14; star[4] = 3; star[5] = 10; star[6] = 8; star[7] = 10; star[8] = 1; star[9] = 14;
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    SetPolyFillMode(dstdc, 1); /* ALTERNATE */
    ret = (DWORD)Polygon(dstdc, star, 5);
    line("alt", ret);
    dump(dp, 0, 9, 9, 15, 1);
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    SetPolyFillMode(dstdc, 2); /* WINDING */
    ret = (DWORD)Polygon(dstdc, star, 5);
    line("wind", ret);
    dump(dp, 0, 9, 9, 15, 2);
    /* 検査 */
    ret = (DWORD)Polygon(NULL, tri, 3);
    line("null.dc", ret);
    ret = (DWORD)Polygon(dstdc, tri, 1);
    line("one", ret);
    ret = (DWORD)Polygon(dstdc, tri, 0);
    line("zero", ret);
    put("gdipoly: end\r\n");
    ExitProcess(42);
}
