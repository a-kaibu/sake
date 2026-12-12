/*
 * GDI の Polygon の縦断シナリオ: 多角形の塗りの規則 (交互と巻き数) と枠の画素を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Polygon(HDC dc, const void *points, int count);
IMPORT int WINAPI SetPolyFillMode(HDC dc, int mode);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HGDIOBJ WINAPI CreateSolidBrush(DWORD color);
IMPORT BOOL WINAPI PolyBezier(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI PolyBezierTo(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *out);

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
    /* 境界が分数になる三角形 (2,2) (9,2) (9,8): NULL ペンで塗りの両端だけを測る */
    {
        static LONG frac[6];
        frac[0] = 2; frac[1] = 2; frac[2] = 9; frac[3] = 2; frac[4] = 9; frac[5] = 8;
        for (i = 0; i < 16 * 16; i++) {
            dp[i] = 0;
        }
        SelectObject(dstdc, GetStockObject(8));
        ret = (DWORD)Polygon(dstdc, frac, 3);
        line("frac", ret);
        dump(dp, 1, 1, 10, 9, 5);
        SelectObject(dstdc, CreatePen(0, 1, 0x00FFFFFFu));
    }
    /* PolyBezier: 1 区間 (2,2) (5,2) (8,5) (11,8) — 画素の並びを測る */
    {
        static LONG bez[8];
        static LONG bez2[12];
        POINT at;
        bez[0] = 2; bez[1] = 2; bez[2] = 5; bez[3] = 2; bez[4] = 8; bez[5] = 5; bez[6] = 11; bez[7] = 8;
        for (i = 0; i < 16 * 16; i++) {
            dp[i] = 0;
        }
        ret = (DWORD)PolyBezier(dstdc, bez, 4);
        line("bez", ret);
        dump(dp, 1, 1, 12, 9, 3);
        at.x = 777;
        at.y = 777;
        GetCurrentPositionEx(dstdc, &at);
        put("bez.pos=");
        put_hex((DWORD)at.x);
        put(" ");
        put_hex((DWORD)at.y);
        put("\r\n");
        /* PolyBezierTo: (1,10) から 2 区間分の点 6 個 — 位置は最後の点に移るか */
        bez2[0] = 4; bez2[1] = 10; bez2[2] = 7; bez2[3] = 13; bez2[4] = 10; bez2[5] = 10;
        bez2[6] = 13; bez2[7] = 10; bez2[8] = 13; bez2[9] = 13; bez2[10] = 10; bez2[11] = 13;
        for (i = 0; i < 16 * 16; i++) {
            dp[i] = 0;
        }
        MoveToEx(dstdc, 1, 10, NULL);
        ret = (DWORD)PolyBezierTo(dstdc, bez2, 6);
        line("bezto", ret);
        dump(dp, 0, 9, 14, 14, 4);
        at.x = 777;
        at.y = 777;
        GetCurrentPositionEx(dstdc, &at);
        put("bezto.pos=");
        put_hex((DWORD)at.x);
        put(" ");
        put_hex((DWORD)at.y);
        put("\r\n");
        /* 検査: 数が足りない・3 の倍数でない・NULL */
        ret = (DWORD)PolyBezier(dstdc, bez, 3);
        line("bez.few", ret);
        ret = (DWORD)PolyBezier(dstdc, bez, 5);
        line("bez.odd", ret);
        ret = (DWORD)PolyBezier(NULL, bez, 4);
        line("bez.null", ret);
        ret = (DWORD)PolyBezierTo(dstdc, bez2, 2);
        line("bezto.few", ret);
    }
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
