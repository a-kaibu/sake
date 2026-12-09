/*
 * GDI の StretchBlt の縦断シナリオ:
 * 伸縮の写像でどの転送元の画素がどこへ写るか、伸縮のモードで縮小がどう変わるかを測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI StretchBlt(HDC dst, int x, int y, int cx, int cy, HDC src, int sx, int sy, int scx, int scy, DWORD rop);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);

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
    HDC srcdc;
    HBITMAP dstbmp;
    HBITMAP srcbmp;
    BYTE *dstbits = NULL;
    BYTE *srcbits = NULL;
    DWORD *dp;
    DWORD *sp;
    int x;
    int i;
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdistr: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    srcbmp = dib32(16, 16, &srcbits);
    dstdc = CreateCompatibleDC(NULL);
    srcdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    SelectObject(srcdc, srcbmp);
    line("setup", dstbits != NULL && srcbits != NULL);
    if (dstbits == NULL || srcbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    sp = (DWORD *)srcbits;
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0x44332211u;
        sp[i] = 0u;
    }
    /* 転送元の device 行 0 (= メモリ行 15): B = 0x40+x (位置符号) */
    for (x = 0; x < 8; x++) {
        sp[15 * 16 + x] = 0x00000040u + (DWORD)x;
    }
    /* 既定のモードで 1 → 4 に拡大: 並び方 */
    sp[15 * 16 + 0] = 0x00000040u;
    ret = (DWORD)StretchBlt(dstdc, 0, 0, 4, 1, srcdc, 0, 0, 1, 1, 0x00CC0020u);
    line("grow14", ret);
    for (x = 0; x < 4; x++) {
        put("a");
        put_hex((DWORD)x);
        put(" ");
        put_hex(dp[15 * 16 + x]);
        put("\r\n");
    }
    /* 3 → 5 の非整数倍拡大 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0x44332211u;
    }
    for (x = 0; x < 3; x++) {
        sp[15 * 16 + x] = 0x00000040u + (DWORD)x;
    }
    ret = (DWORD)StretchBlt(dstdc, 0, 0, 5, 1, srcdc, 0, 0, 3, 1, 0x00CC0020u);
    line("grow35", ret);
    for (x = 0; x < 5; x++) {
        put("b");
        put_hex((DWORD)x);
        put(" ");
        put_hex(dp[15 * 16 + x]);
        put("\r\n");
    }
    /* 4 → 2 の縮小: 画素の値を大きく違えて、混ざるか選ばれるか */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0x44332211u;
    }
    sp[15 * 16 + 0] = 0x00000010u;
    sp[15 * 16 + 1] = 0x00000020u;
    sp[15 * 16 + 2] = 0x00000030u;
    sp[15 * 16 + 3] = 0x00000040u;
    ret = (DWORD)StretchBlt(dstdc, 0, 0, 2, 1, srcdc, 0, 0, 4, 1, 0x00CC0020u);
    line("shrink42", ret);
    for (x = 0; x < 2; x++) {
        put("c");
        put_hex((DWORD)x);
        put(" ");
        put_hex(dp[15 * 16 + x]);
        put("\r\n");
    }
    /* モードを変えた縮小: 1 BLACKONWHITE, 2 WHITEONBLACK, 3 COLORONCOLOR, 4 HALFTONE */
    for (i = 1; i <= 4; i++) {
        int mode;
        for (x = 0; x < 16 * 16; x++) {
            dp[x] = 0x44332211u;
        }
        mode = i;
        SetStretchBltMode(dstdc, mode);
        ret = (DWORD)StretchBlt(dstdc, 0, 0, 2, 1, srcdc, 0, 0, 4, 1, 0x00CC0020u);
        put("m");
        put_hex((DWORD)mode);
        put(" ");
        put_hex(ret);
        put(" ");
        put_hex(dp[15 * 16 + 0]);
        put(" ");
        put_hex(dp[15 * 16 + 1]);
        put("\r\n");
    }
    /* 検査 */
    ret = (DWORD)StretchBlt(NULL, 0, 0, 2, 1, srcdc, 0, 0, 4, 1, 0x00CC0020u);
    line("null.dc", ret);
    ret = (DWORD)StretchBlt(dstdc, 0, 0, 0, 1, srcdc, 0, 0, 4, 1, 0x00CC0020u);
    line("zero.width", ret);
    ret = (DWORD)StretchBlt(dstdc, 0, 0, -2, 1, srcdc, 0, 0, 4, 1, 0x00CC0020u);
    line("neg.width", ret);
    put("gdistr: end\r\n");
    ExitProcess(42);
}
