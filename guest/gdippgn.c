/*
 * 道のグラデーションの筆で長方形を塗った画素を出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT DWORD WINAPI GdipCreatePathGradientI(const int *points, int count, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPathGradientCenterColor(GPOBJ brush, DWORD color);
IMPORT DWORD WINAPI GdipSetPathGradientSurroundColorsWithCount(GPOBJ brush, const DWORD *colors, int *count);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ g, GPOBJ brush, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipCreatePathGradient(const DWORD *points, int count, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetPathGradientCenterPoint(GPOBJ brush, const DWORD *point);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
static DWORD canvas[64 * 64];
typedef struct { int n; DWORD points[12]; DWORD center; int m; DWORD around[6]; int moved; DWORD at[2]; int rect[4]; DWORD back; } Case;
static const Case CASES[12] = {
    {3, {0x41c00000, 0x42380000, 0x42100000, 0x42240000, 0x41c80000, 0x41a80000}, 0x35f9e078, 2, {0xd1b7bf3c, 0xc3fc55f8}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0xff994634},
    {5, {0x41c6601e, 0x422012b8, 0x422e1575, 0x41751dce, 0x424a2a7d, 0x41e691f9, 0x4241605a, 0x40eedbf2, 0x41a87284, 0x40444fad}, 0x4c5fac4c, 3, {0x7ee20dd2, 0x5544f65b, 0x6c5ecd05}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0x0},
    {6, {0x41c00000, 0x421c0000, 0x42040000, 0x42380000, 0x41500000, 0x41a80000, 0x42780000, 0x41e00000, 0x426c0000, 0x42600000, 0x42180000, 0x41b80000}, 0xedeb0085, 3, {0x3b7417d2, 0xf33776bd, 0x1e0e11a4}, 1, {0x41b98c25, 0x41472f92}, {0, 0, 64, 64}, 0xff12ac34},
    {4, {0x40b5028f, 0x41e3ed19, 0x408f72dc, 0x42271c48, 0x41fa3998, 0x4259cd95, 0x42687c61, 0x41807153}, 0x2214b320, 3, {0xddd52083, 0x938f03cc, 0xc71455a7}, 0, {0x0, 0x0}, {8, 14, 18, 23}, 0x0},
    {5, {0x42380000, 0x41c80000, 0x41880000, 0x42580000, 0x41600000, 0x42500000, 0x42580000, 0x42080000, 0x41980000, 0x42680000}, 0xb87f2fa9, 4, {0xf3f53cfb, 0x39c7c90f, 0x2d6b80fd, 0xbd0363ab}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0xff0df693},
    {4, {0x403f195b, 0x41611ca9, 0x42544551, 0x42541574, 0x416c23e7, 0x41aacf90, 0x41e2bab5, 0x41b9c914}, 0x2e984060, 4, {0xbbcf4090, 0x46c593fa, 0x1587d835, 0xb27f645e}, 1, {0x4236e172, 0x41ca1aca}, {0, 0, 64, 64}, 0x0},
    {5, {0x42000000, 0x42180000, 0x41500000, 0x42640000, 0x41980000, 0x40400000, 0x42600000, 0x425c0000, 0x42300000, 0x42000000}, 0x1b5a61e1, 4, {0x3ee600de, 0x9983e48e, 0x7c6280e0, 0xe4b94a69}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0xffd4e4d8},
    {3, {0x4201f715, 0x41dc4050, 0x41ec906d, 0x42080291, 0x4170774c, 0x42749703}, 0x351b6ae3, 2, {0xcc07bfe9, 0xcb5ac46f}, 0, {0x0, 0x0}, {21, 18, 32, 10}, 0x0},
    {6, {0x41100000, 0x40800000, 0x41b80000, 0x42240000, 0x42700000, 0x423c0000, 0x42100000, 0x42280000, 0x42400000, 0x41b00000, 0x42640000, 0x41c00000}, 0x31356d8a, 2, {0xcc02fa3a, 0xa5ce7659}, 1, {0x413b9a68, 0x4243f79a}, {0, 0, 64, 64}, 0xffa9980a},
    {5, {0x40ca94de, 0x426e91a3, 0x4251c3e8, 0x41a0b3c3, 0x424c20b7, 0x40643dce, 0x4108b256, 0x41aa66af, 0x426e3a70, 0x402db51c}, 0x86aa68da, 5, {0xbc8c6067, 0x68e0d2dc, 0xeeda73e2, 0x2b8cd213, 0xc1246e23}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0x0},
    {3, {0x42280000, 0x42380000, 0x41f00000, 0x41100000, 0x41e00000, 0x42580000}, 0xa9ce7604, 2, {0x2e899ec1, 0x808f8fc8}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0xffb1cb29},
    {5, {0x419c603a, 0x42589b1f, 0x4118aa0c, 0x423abbeb, 0x41dba318, 0x41018d77, 0x4194c81a, 0x41fbc1ab, 0x4121e016, 0x421e62f1}, 0xbd12f743, 5, {0x9ab7f9a0, 0xc38d7eb5, 0xaf98009b, 0xb47cdec9, 0xe6c3fdbc}, 1, {0x42213482, 0x419fef60}, {27, 23, 8, 28}, 0x0},
};
void entry(void) {
    DWORD token; int k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (k = 0; k < 12; k++) {
        const Case *c = &CASES[k];
        GPOBJ image = 0, g = 0, brush = 0;
        DWORD status; int n = c->m;
        for (i = 0; i < 64 * 64; i++) canvas[i] = c->back;
        GdipCreateBitmapFromScan0(64, 64, 256, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipCreatePathGradient(c->points, c->n, 4, &brush);
        GdipSetPathGradientCenterColor(brush, c->center);
        GdipSetPathGradientSurroundColorsWithCount(brush, c->around, &n);
        if (c->moved) GdipSetPathGradientCenterPoint(brush, c->at);
        status = GdipFillRectangleI(g, brush, c->rect[0], c->rect[1], c->rect[2], c->rect[3]);
        GdipDeleteBrush(brush);
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        say("r "); say_hex((DWORD)k); say(" "); say_status(status); end_line();
        for (i = 0; i < 64 * 64; i++) if (canvas[i] != c->back) { say("p "); say_hex((DWORD)i); say(" "); say_hex(canvas[i]); end_line(); }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
