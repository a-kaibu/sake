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
    {4, {0x41d80000, 0x42580000, 0x41300000, 0x422c0000, 0x41a00000, 0x42180000, 0x42340000, 0x41400000}, 0xff870d67, 0xff3c6e30, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x422c0000, 0x42040000, 0x41900000, 0x42180000, 0x42340000, 0x41c80000}, 0xffb1a4a4, 0xff0ad67e, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x42580000, 0x42100000, 0x41880000, 0x42680000, 0x41b80000, 0x41c00000, 0x41f00000, 0x40800000, 0x42340000, 0x41900000, 0x421c0000, 0x41f80000}, 0xff27a1d4, 0xffbdb39a, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x42440000, 0x42440000, 0x41600000, 0x42140000, 0x42440000, 0x41b80000}, 0xff7c1589, 0xff26ae54, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {4, {0x42300000, 0x42180000, 0x41900000, 0x42080000, 0x41880000, 0x40e00000, 0x42300000, 0x40a00000}, 0xffc13a13, 0xfff305be, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x42280000, 0x42240000, 0x41600000, 0x42080000, 0x42140000, 0x41a80000}, 0xffe3371d, 0xff892bb3, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x41f80000, 0x42240000, 0x41e00000, 0x42300000, 0x41980000, 0x426c0000, 0x40000000, 0x42080000, 0x41100000, 0x41f80000, 0x421c0000, 0x41e80000}, 0xff7dd58a, 0xff11f329, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {4, {0x42580000, 0x42480000, 0x41d00000, 0x422c0000, 0x40c00000, 0x41980000, 0x42480000, 0x41e80000}, 0xffd56aa6, 0xffed54b2, 0, {0x00000000, 0x00000000}, {10, 11, 29, 24}},
    {5, {0x42168369, 0x42286c45, 0x42297e63, 0x425075c9, 0x4201a80d, 0x422e3de2, 0x418fe9a3, 0x421b73d0, 0x426588a6, 0x419640cc}, 0xff707198, 0xffce26f2, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x42416c5e, 0x42164165, 0x41fad8b1, 0x423e3c0d, 0x41d0167d, 0x425ed7f2, 0x40473b5c, 0x420cb897, 0x420547fe, 0x41bcbbf1, 0x423582ca, 0x4124cb7c}, 0xff6d13be, 0xff7c0579, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x4273c613, 0x4207cae9, 0x41e4225d, 0x4257e799, 0x41d974f7, 0x4233b4cc, 0x40975080, 0x41d0497c, 0x41e03018, 0x41b6935b, 0x4205951e, 0x41a85514}, 0xff206424, 0xff4dd4a5, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {5, {0x421529a7, 0x422da78e, 0x41720d71, 0x4234232a, 0x41cb7f06, 0x41cd6317, 0x4243bcaf, 0x413018cf, 0x4251dff0, 0x416c78fc}, 0xff9aed85, 0xff504938, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x4242c4fd, 0x426393ef, 0x4202d4bf, 0x424b851f, 0x41f58b54, 0x41b6b505}, 0xff845033, 0xff4f6676, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {5, {0x426cdeee, 0x422e2c96, 0x4021fec0, 0x41d98e4a, 0x41b974c2, 0x41e439e2, 0x41d407d7, 0x41705d0e, 0x422353f3, 0x413b1548}, 0xff63afd3, 0xffe02b88, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x4242ea9c, 0x420afe47, 0x4240dd0b, 0x42119f4e, 0x42660f8c, 0x4230258b, 0x41f14e7d, 0x422efc9e, 0x41aa2f0a, 0x41ca6627, 0x41a5801d, 0x415b88d5}, 0xffd1fcb3, 0xffaed778, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {5, {0x42040363, 0x4274b3e6, 0x41a6a114, 0x42274e96, 0x41bd61fe, 0x41c5089e, 0x421b2613, 0x41981778, 0x423f0fd3, 0x41b854b4}, 0xffb43617, 0xff6eeb04, 0, {0x00000000, 0x00000000}, {6, 21, 15, 16}},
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
