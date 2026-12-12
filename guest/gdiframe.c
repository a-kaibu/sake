/*
 * GDI の Polyline と FrameRect と InvertRect の縦断シナリオ。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Polyline(HDC dc, const void *points, int count);
IMPORT int WINAPI FrameRect(HDC dc, const void *rect, HGDIOBJ brush);
IMPORT BOOL WINAPI InvertRect(HDC dc, const void *rect);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, void *pos);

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
    int x;
    int y;
    int i;
    DWORD ret;
    static LONG pts[8];
    static LONG rc[4];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiframe: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    SelectObject(dstdc, CreatePen(0, 1, 0x00FFFFFFu));
    /* Polyline (2,2)-(8,2)-(8,6): 角の画素はどうなるか、最後の端点は */
    pts[0] = 2; pts[1] = 2; pts[2] = 8; pts[3] = 2; pts[4] = 8; pts[5] = 6; pts[6] = 0; pts[7] = 0;
    ret = (DWORD)Polyline(dstdc, pts, 3);
    line("polyline", ret);
    for (y = 1; y <= 7; y++) {
        put("l");
        put_hex((DWORD)y);
        put(" ");
        for (x = 1; x <= 9; x++) {
            put(dp[(15 - y) * 16 + x] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
    /* 現在の位置は動くか */
    {
        LONG pos[2];
        pos[0] = -1; pos[1] = -1;
        GetCurrentPositionEx(dstdc, pos);
        put("pos ");
        put_hex((DWORD)pos[0]);
        put(" ");
        put_hex((DWORD)pos[1]);
        put("\r\n");
    }
    /* FrameRect (2,9)-(8,13): 枠の画素。ブラシは白 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    rc[0] = 2; rc[1] = 9; rc[2] = 8; rc[3] = 13;
    ret = (DWORD)FrameRect(dstdc, rc, GetStockObject(0));
    line("frame", ret);
    for (y = 8; y <= 13; y++) {
        put("f");
        put_hex((DWORD)y);
        put(" ");
        for (x = 1; x <= 9; x++) {
            put(dp[(15 - y) * 16 + x] != 0 ? "x" : ".");
        }
        put("\r\n");
    }
    /* InvertRect (3,1)-(6,4): 元の画素を決めて反転 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0x00FF00FFu;
    }
    dp[(15 - 1) * 16 + 3] = 0x00112233u;
    rc[0] = 3; rc[1] = 1; rc[2] = 6; rc[3] = 4;
    ret = (DWORD)InvertRect(dstdc, rc);
    line("invert", ret);
    put("i0 ");
    put_hex(dp[(15 - 1) * 16 + 3]);
    put("\r\n");
    put("i1 ");
    put_hex(dp[(15 - 2) * 16 + 4]);
    put("\r\n");
    put("i2 ");
    put_hex(dp[(15 - 5) * 16 + 4]);
    put("\r\n");
    /* 逆転した矩形: FrameRect は FALSE で何も描かず、InvertRect と FillRect は正規化する */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    rc[0] = 6; rc[1] = 4; rc[2] = 3; rc[3] = 1;
    ret = (DWORD)FrameRect(dstdc, rc, GetStockObject(0));
    line("frame.inv", ret);
    put("fp ");
    put_hex(dp[(15 - 1) * 16 + 3]);
    put("\r\n");
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0x00FF00FFu;
    }
    ret = (DWORD)InvertRect(dstdc, rc);
    line("invert.inv", ret);
    put("ip ");
    put_hex(dp[(15 - 1) * 16 + 3]);
    put("\r\n");
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)FillRect(dstdc, (const RECT *)rc, (HBRUSH)GetStockObject(0));
    line("fill.inv", ret);
    put("fin ");
    put_hex(dp[(15 - 1) * 16 + 3]);
    put("\r\n");
    put("fout ");
    put_hex(dp[(15 - 1) * 16 + 6]);
    put("\r\n");
    /* 検査 */
    ret = (DWORD)Polyline(NULL, pts, 3);
    line("null.poly", ret);
    ret = (DWORD)InvertRect(NULL, rc);
    line("null.inv", ret);
    ret = (DWORD)Polyline(dstdc, pts, 1);
    line("one", ret);
    put("gdiframe: end\r\n");
    ExitProcess(42);
}
