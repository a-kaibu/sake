/*
 * GDI の StretchDIBits の縦断シナリオ: メモリの DIB から DC への転送の規則を測る。
 * 位置で符号化した画素を使い、行の順・写像・戻り値を読む。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI StretchDIBits(HDC dc, int xd, int yd, int dw, int dh, int xs, int ys, int sw, int sh, const void *bits, const void *info, UINT usage, DWORD rop);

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

static void dump(DWORD *dp, int stride, int height, int x0, int y0, int x1, int y1, int tag) {
    int x;
    int y;
    for (y = y0; y <= y1; y++) {
        put("d");
        put_hex((DWORD)tag);
        put_hex((DWORD)y);
        put(" ");
        for (x = x0; x <= x1; x++) {
            put_hex(dp[(height - 1 - y) * stride + x] & 0xFFu);
        }
        put("\r\n");
    }
}

void entry(void) {
    HDC dstdc;
    HBITMAP dstbmp;
    BYTE *dstbits = NULL;
    DWORD *dp;
    static DWORD src[64];
    static BYTE hdr[64];
    DWORD *hp = (DWORD *)hdr;
    int i;
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdistretch: start\r\n");
    dstbmp = dib32(16, 16, &dstbits);
    dstdc = CreateCompatibleDC(NULL);
    SelectObject(dstdc, dstbmp);
    line("setup", dstbits != NULL);
    if (dstbits == NULL) {
        ExitProcess(42);
    }
    dp = (DWORD *)dstbits;
    /* 転送元 8x8: memory 行 m・列 x は B=0x40+x+8*m */
    for (i = 0; i < 64; i++) {
        int m = i / 8;
        int xx = i % 8;
        src[i] = (DWORD)(0x40 + xx + 8 * m);
    }
    for (i = 0; i < 16; i++) {
        hp[i] = 0;
    }
    hp[0] = 40; hp[1] = 8; hp[2] = 8; hp[3] = 1 | (32u << 16); hp[4] = 0;
    /* 1:1 の転送 (2,2)-(10,10): 行の順は */
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 8, 8, 0, 0, 8, 8, src, hdr, 0, 0x00CC0020u);
    line("copy", ret);
    dump(dp, 16, 16, 2, 2, 5, 5, 0);
    /* 2 倍の拡大 (2,7)-(18,15) に 8x8→16x8 は入らないので 4x4→8x8: xs,ys=0,0 sw,sh=4,4 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)StretchDIBits(dstdc, 2, 7, 8, 8, 0, 0, 4, 4, src, hdr, 0, 0x00CC0020u);
    line("expand", ret);
    dump(dp, 16, 16, 2, 7, 9, 10, 1);
    /* 4x4→2x2 の縮小 (モード既定) */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 2, 2, 0, 0, 4, 4, src, hdr, 0, 0x00CC0020u);
    line("shrink", ret);
    dump(dp, 16, 16, 2, 2, 3, 3, 2);
    /* 部分の転送 (xs,ys)=(2,2) sw,sh=2,2 を 1:1 で */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 2, 2, 2, 2, 2, 2, src, hdr, 0, 0x00CC0020u);
    line("part", ret);
    dump(dp, 16, 16, 2, 2, 3, 3, 3);
    /* 上向きの転送元 (高さが負) */
    hp[2] = (DWORD)-8;
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 8, 8, 0, 0, 8, 8, src, hdr, 0, 0x00CC0020u);
    line("topdown", ret);
    dump(dp, 16, 16, 2, 2, 4, 4, 4);
    hp[2] = 8;
    /* 横の縮小の判別: 8x1→4x1、列をビットで符号化 (x の列は 1<<x) */
    for (i = 0; i < 64; i++) {
        int xx = i % 8;
        src[i] = (DWORD)(1u << xx);
    }
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 4, 1, 0, 0, 8, 1, src, hdr, 0, 0x00CC0020u);
    line("hshrink", ret);
    dump(dp, 16, 16, 2, 2, 5, 2, 5);
    /* 横の拡大の判別: 8x1→12x1 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 12, 1, 0, 0, 8, 1, src, hdr, 0, 0x00CC0020u);
    line("hexpand", ret);
    dump(dp, 16, 16, 2, 2, 13, 2, 6);
    /* 縦の縮小の判別: 1x8→1x4、行走用をビットで (memory 行 m は 1<<(m+4)) */
    for (i = 0; i < 64; i++) {
        int m = i / 8;
        src[i] = (DWORD)(1u << (m + 4));
    }
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 1, 4, 0, 0, 1, 8, src, hdr, 0, 0x00CC0020u);
    line("vshrink", ret);
    dump(dp, 16, 16, 2, 2, 2, 5, 7);
    /* 戻り値の判別: sh を画像の高さより小さく */
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 1, 1, 0, 0, 1, 2, src, hdr, 0, 0x00CC0020u);
    line("ret.sh2", ret);
    /* 位置符号に戻す */
    for (i = 0; i < 64; i++) {
        int m = i / 8;
        int xx = i % 8;
        src[i] = (DWORD)(0x40 + xx + 8 * m);
    }
    /* 検査 */
    ret = (DWORD)StretchDIBits(NULL, 2, 2, 8, 8, 0, 0, 8, 8, src, hdr, 0, 0x00CC0020u);
    line("null.dc", ret);
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, 0, 8, 0, 0, 8, 8, src, hdr, 0, 0x00CC0020u);
    line("zero.dw", ret);
    ret = (DWORD)StretchDIBits(dstdc, 2, 2, -8, 8, 0, 0, 8, 8, src, hdr, 0, 0x00CC0020u);
    line("neg.dw", ret);
    put("gdistretch: end\r\n");
    ExitProcess(42);
}
