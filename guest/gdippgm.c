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
    {5, {0x41900000, 0x41300000, 0x42580000, 0x42480000, 0x41600000, 0x41900000, 0x40e00000, 0x41600000, 0x42080000, 0x40a00000}, 0xff813784, 2, {0xff982ec5, 0xff319d08}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0x0},
    {3, {0x426771bf, 0x41eb6a0a, 0x411cde12, 0x42233017, 0x4086caec, 0x42198da0}, 0xff309620, 3, {0xff6373ae, 0xffa5f8af, 0xff954e49}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0x0},
    {4, {0x42680000, 0x425c0000, 0x41e80000, 0x41f00000, 0x42780000, 0x41000000, 0x42700000, 0x42300000}, 0xffbc93b5, 3, {0xff055b3f, 0xff3fee06, 0xff9aa11b}, 1, {0x417e88b2, 0x419ee89f}, {0, 0, 64, 64}, 0x0},
    {5, {0x4212cebd, 0x41889b23, 0x416808bc, 0x4070631d, 0x40fb546a, 0x40fc8c84, 0x41258ed2, 0x41f540d1, 0x4241143f, 0x42168915}, 0xff291f0e, 4, {0xff5bb4b9, 0xff4b807f, 0xfff4a0fe, 0xff184aa3}, 0, {0x0, 0x0}, {6, 9, 27, 14}, 0x0},
    {6, {0x42100000, 0x41b00000, 0x41900000, 0x41000000, 0x42340000, 0x42480000, 0x42440000, 0x42240000, 0x42480000, 0x42240000, 0x41900000, 0x42380000}, 0xff305302, 5, {0xffbf11c0, 0xffdadb1c, 0xff064f23, 0xff08fb33, 0xffd87620}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0x0},
    {4, {0x41ac7d96, 0x4251bef8, 0x424c5d35, 0x425809a5, 0x426c70e3, 0x419194e5, 0x41287e85, 0x40a6dd61}, 0xff36354d, 3, {0xff89abdb, 0xff77aa02, 0xff3d103f}, 1, {0x417230f0, 0x420831c4}, {0, 0, 64, 64}, 0x0},
    {6, {0x42580000, 0x41f80000, 0x41e80000, 0x42640000, 0x41900000, 0x41a80000, 0x41d00000, 0x42100000, 0x42400000, 0x41b00000, 0x42240000, 0x42040000}, 0xff018557, 4, {0xff8ce978, 0xffde06b6, 0xffe58955, 0xff7e0fad}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0x0},
    {6, {0x41e9f3bb, 0x4222cb85, 0x4200437c, 0x4229443f, 0x419b7921, 0x40341d41, 0x41dad2a1, 0x40bb9932, 0x41871bae, 0x42177eca, 0x422dac57, 0x42625e52}, 0xff0cb084, 3, {0xffadaf6c, 0xff93040b, 0xff8e281c}, 0, {0x0, 0x0}, {26, 11, 26, 23}, 0x0},
    {5, {0x41000000, 0x42180000, 0x42100000, 0x42400000, 0x42280000, 0x41a00000, 0x41a80000, 0x42640000, 0x42440000, 0x42140000}, 0xff608cbf, 5, {0xff87a8d2, 0xffc44e37, 0xff4f309e, 0xffb80998, 0xffd9f0f3}, 1, {0x420f64cf, 0x422cc16a}, {0, 0, 64, 64}, 0x0},
    {5, {0x422976a5, 0x4189446b, 0x4273c313, 0x4104f01c, 0x41e8005a, 0x41f17352, 0x423aa82d, 0x418a06c8, 0x413bc58c, 0x423a977a}, 0xff6fdad8, 5, {0xffc984e7, 0xffaf9565, 0xff934096, 0xffcd1fc4, 0xffe72df0}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0x0},
    {6, {0x41f00000, 0x42300000, 0x42040000, 0x41f00000, 0x41200000, 0x42240000, 0x42580000, 0x41200000, 0x40a00000, 0x42180000, 0x40c00000, 0x42100000}, 0xff3ca33f, 3, {0xffe90f4c, 0xffbd531e, 0xff73adb8}, 0, {0x0, 0x0}, {0, 0, 64, 64}, 0x0},
    {4, {0x425d09ff, 0x41561903, 0x41e99950, 0x4037a32f, 0x41298521, 0x41f7555b, 0x4230348f, 0x411c29bd}, 0xff0e605f, 4, {0xffc2fa71, 0xff278a8c, 0xffa4f79e, 0xffc04b98}, 1, {0x4213a0d6, 0x42426d59}, {15, 16, 8, 8}, 0x0},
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
