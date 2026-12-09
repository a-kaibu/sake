/*
 * GDI の SetDIBitsToDevice の縦断シナリオ: 伸縮なしの転送の規則を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT int WINAPI SetDIBitsToDevice(HDC dc, int xd, int yd, DWORD dw, DWORD dh, int xs, int ys, UINT start, UINT lines, const void *bits, const void *info, UINT usage);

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
    put("gditodev: start\r\n");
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
    /* 全部の転送 (2,2) 幅 8 高さ 8、start=0 lines=8 */
    ret = (DWORD)SetDIBitsToDevice(dstdc, 2, 2, 8, 8, 0, 0, 0, 8, src, hdr, 0);
    line("copy", ret);
    dump(dp, 16, 16, 2, 2, 5, 5, 0);
    /* 部分: xs=2,ys=2 幅 2 高さ 2 を (6,6) へ。start=0 lines=8 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)SetDIBitsToDevice(dstdc, 6, 6, 2, 2, 2, 2, 0, 8, src, hdr, 0);
    line("part", ret);
    dump(dp, 16, 16, 6, 6, 7, 7, 1);
    /* start=2 lines=2: バッファの読む位置と行の選び方 */
    for (i = 0; i < 16 * 16; i++) {
        dp[i] = 0;
    }
    ret = (DWORD)SetDIBitsToDevice(dstdc, 2, 2, 8, 8, 0, 0, 2, 2, src, hdr, 0);
    line("start", ret);
    dump(dp, 16, 16, 2, 2, 4, 9, 2);
    /* 検査 */
    ret = (DWORD)SetDIBitsToDevice(NULL, 2, 2, 8, 8, 0, 0, 0, 8, src, hdr, 0);
    line("null.dc", ret);
    ret = (DWORD)SetDIBitsToDevice(dstdc, 2, 2, 0, 8, 0, 0, 0, 8, src, hdr, 0);
    line("zero.w", ret);
    put("gditodev: end\r\n");
    ExitProcess(42);
}
