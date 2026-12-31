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
typedef struct { int n; DWORD points[12]; DWORD center, around; int moved; DWORD at[2]; int rect[4]; } Case;
static const Case CASES[16] = {
    {4, {0x41f80000, 0x422c0000, 0x41f00000, 0x42700000, 0x41a80000, 0x42540000, 0x42340000, 0x41d80000}, 0x8e3d06ca, 0xc2b75825, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {4, {0x41880000, 0x42180000, 0x40400000, 0x42140000, 0x41b00000, 0x41b80000, 0x426c0000, 0x41a80000}, 0x8b627766, 0x60195557, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {4, {0x421c0000, 0x42040000, 0x41e80000, 0x41b00000, 0x42200000, 0x41100000, 0x425c0000, 0x41a80000}, 0xcb0a0d80, 0xe19b9cd8, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x421c0000, 0x42000000, 0x423c0000, 0x42280000, 0x42000000, 0x42300000, 0x41d80000, 0x422c0000, 0x40e00000, 0x421c0000, 0x41300000, 0x41d00000}, 0x198787c6, 0x604f034a, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x42040000, 0x421c0000, 0x41000000, 0x42400000, 0x40e00000, 0x41b80000, 0x420c0000, 0x41b00000, 0x42140000, 0x41b80000, 0x42480000, 0x41b00000}, 0x60e65136, 0x1e26f05d, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x41b80000, 0x42340000, 0x41a00000, 0x42080000, 0x41880000, 0x41a00000, 0x41980000, 0x41a00000, 0x42140000, 0x41700000, 0x422c0000, 0x40c00000}, 0x4a08a05, 0x24e3e0a1, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x423c0000, 0x42280000, 0x42180000, 0x42380000, 0x42200000, 0x41700000}, 0x520f0aea, 0xfd098282, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {5, {0x424c0000, 0x423c0000, 0x42200000, 0x42340000, 0x41980000, 0x41600000, 0x41d00000, 0x41980000, 0x426c0000, 0x41980000}, 0xd8318b7c, 0xa6140c3a, 0, {0x00000000, 0x00000000}, {26, 7, 11, 21}},
    {3, {0x41200000, 0x41600000, 0x41b80000, 0x41b00000, 0x41f00000, 0x41c00000}, 0xbcb5aa52, 0xf47e6a7d, 1, {0x41c80000, 0x42080000}, {0, 0, 64, 64}},
    {3, {0x42140000, 0x426c0000, 0x41a00000, 0x40e00000, 0x42500000, 0x41900000}, 0x399a8500, 0x9ef85d7b, 1, {0x42000000, 0x41d00000}, {0, 0, 64, 64}},
    {6, {0x424c0000, 0x42040000, 0x41700000, 0x42580000, 0x41a80000, 0x41b80000, 0x41b00000, 0x41b80000, 0x42180000, 0x40e00000, 0x42580000, 0x41b00000}, 0xd3e1b677, 0x7334f2d5, 1, {0x42100000, 0x42140000}, {0, 0, 64, 64}},
    {5, {0x42440000, 0x42240000, 0x41600000, 0x42500000, 0x41f80000, 0x41980000, 0x420c0000, 0x41500000, 0x42480000, 0x41700000}, 0xb9abff8a, 0x4392a9e6, 1, {0x41a00000, 0x42040000}, {0, 0, 64, 64}},
    {3, {0x41f80000, 0x41900000, 0x41f00000, 0x40e00000, 0x425c0000, 0x41e80000}, 0x975ed0ba, 0x521f72ed, 1, {0x41d80000, 0x42240000}, {0, 0, 64, 64}},
    {6, {0x42200000, 0x42480000, 0x42140000, 0x42340000, 0x42140000, 0x42580000, 0x41100000, 0x42140000, 0x41800000, 0x42000000, 0x41c80000, 0x41d00000}, 0xea89ae7a, 0x1234b012, 1, {0x41f00000, 0x42180000}, {0, 0, 64, 64}},
    {6, {0x41d00000, 0x42140000, 0x41100000, 0x42440000, 0x41e00000, 0x40c00000, 0x41f00000, 0x41700000, 0x42200000, 0x40e00000, 0x42540000, 0x41f80000}, 0xf83269ef, 0xf73a2e51, 1, {0x42240000, 0x41a80000}, {0, 0, 64, 64}},
    {3, {0x41800000, 0x423c0000, 0x41500000, 0x42000000, 0x42240000, 0x41600000}, 0xe5900741, 0x249936a7, 1, {0x41e00000, 0x42300000}, {3, 11, 25, 13}},
};
void entry(void) {
    DWORD token; int k, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (k = 0; k < 16; k++) {
        const Case *c = &CASES[k];
        GPOBJ image = 0, g = 0, brush = 0;
        DWORD status; int n = 1;
        for (i = 0; i < 64 * 64; i++) canvas[i] = 0;
        GdipCreateBitmapFromScan0(64, 64, 256, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipCreatePathGradient(c->points, c->n, 4, &brush);
        GdipSetPathGradientCenterColor(brush, c->center);
        GdipSetPathGradientSurroundColorsWithCount(brush, &c->around, &n);
        if (c->moved) GdipSetPathGradientCenterPoint(brush, c->at);
        status = GdipFillRectangleI(g, brush, c->rect[0], c->rect[1], c->rect[2], c->rect[3]);
        GdipDeleteBrush(brush);
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        say("r "); say_hex((DWORD)k); say(" "); say_status(status); end_line();
        for (i = 0; i < 64 * 64; i++) if (canvas[i]) { say("p "); say_hex((DWORD)i); say(" "); say_hex(canvas[i]); end_line(); }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
