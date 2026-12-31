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
    {6, {0x42348d8f, 0x421b9966, 0x42217076, 0x42643cb7, 0x420f9186, 0x41906ca3, 0x422c078a, 0x4184642a, 0x4247acdc, 0x418b54ca, 0x423a2501, 0x41c7dda6}, 0x860ec89b, 0xd3b243c5, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x42188a9c, 0x4217f075, 0x41b097a7, 0x418bc40b, 0x422fe518, 0x41a80d71}, 0x495da06b, 0xcd58ac2d, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x4258121c, 0x420b266a, 0x420e373e, 0x4252a416, 0x415e5851, 0x421495b2, 0x41875450, 0x41f5c060, 0x41d085ab, 0x41c99147, 0x4215cb43, 0x412f1b1c}, 0x551c9c0d, 0x3b88d28e, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {6, {0x42333f71, 0x4205eaff, 0x4232c93d, 0x42312cf7, 0x42430485, 0x4241e6ac, 0x421eb02e, 0x4270e721, 0x41bd3132, 0x40bee80c, 0x4206f418, 0x41ba3031}, 0x5d7b6eaa, 0x2809b6e5, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {5, {0x422ef1de, 0x424dd21b, 0x41914b7f, 0x425669e1, 0x41b1d8cb, 0x41f19c98, 0x41daf7fa, 0x40fd9ff1, 0x42073879, 0x41ae2284}, 0x193b48f0, 0xd95fc9d2, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x4181fbd4, 0x420ad9a9, 0x41922d11, 0x41d7723b, 0x4148323c, 0x413cedc8}, 0x6f081f4b, 0x5436d804, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {5, {0x423f849b, 0x420552e4, 0x420149f7, 0x425dd9bf, 0x420990d4, 0x4180d292, 0x424204ec, 0x41182702, 0x425fe750, 0x41d4e65a}, 0x1d141b70, 0x9b3efe0b, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {5, {0x42520409, 0x420e7e84, 0x408fe702, 0x41a90873, 0x41f0ce1e, 0x41ac1b39, 0x420d6e52, 0x4180fe36, 0x422736ae, 0x4139e587}, 0xdce6f875, 0x96617a19, 0, {0x00000000, 0x00000000}, {24, 4, 21, 17}},
    {3, {0x424869ce, 0x4201d7d7, 0x42499aee, 0x42309ebc, 0x42261830, 0x422c5cf8}, 0xc869d57c, 0x3bf372cf, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {4, {0x41f88cac, 0x4257503c, 0x41bc1c1e, 0x40989235, 0x41841fa3, 0x4256c74f, 0x42350b1d, 0x411b96dc}, 0x6d5889ff, 0xc812f12, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x4225d34a, 0x42481505, 0x41496cbe, 0x41b3e03e, 0x420dcbb3, 0x41b3d206}, 0xa740b54f, 0xca377368, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {4, {0x42026e91, 0x423b3586, 0x41e345e1, 0x4084ca17, 0x41988268, 0x426c8570, 0x41fb2fc6, 0x40db10c6}, 0x55e8c25f, 0x3dd13156, 0, {0x00000000, 0x00000000}, {0, 0, 64, 64}},
    {3, {0x422c037f, 0x4209036d, 0x41e5a901, 0x42237449, 0x41e85eb4, 0x416a07bf}, 0xcb9b2dfe, 0xe1c9b54e, 1, {0x420effc1, 0x41cc8695}, {0, 0, 64, 64}},
    {4, {0x423865df, 0x42463122, 0x41d64e5b, 0x423f3758, 0x42439d9c, 0x41b52ca1, 0x4263299e, 0x419f182a}, 0x7b83ff71, 0xf2a872e0, 1, {0x41e62bc8, 0x422649ee}, {0, 0, 64, 64}},
    {5, {0x40884739, 0x41d01835, 0x4120dd70, 0x41480025, 0x41cac094, 0x41c4ab66, 0x41fad987, 0x40f2c514, 0x4200fd9c, 0x4195809c}, 0x3ba4b0c2, 0x96d901ea, 1, {0x421bdf5a, 0x41d7f2cc}, {0, 0, 64, 64}},
    {4, {0x40dcd3cd, 0x41f33e80, 0x417d6fbb, 0x41d2a55a, 0x41dc8a9c, 0x4198a32f, 0x4220d565, 0x41f407c6}, 0x853269d3, 0xcbee7810, 1, {0x420d21fe, 0x422f932e}, {1, 21, 16, 13}},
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
