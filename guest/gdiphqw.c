#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// 高品質の補間で GdipDrawImage する、横に大きく伸び縮みする系統 (ちょうど 2 分の 1 と、その近くの大きさ)。
// 一行の全画素を出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectI(GPOBJ g, GPOBJ image, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipSetClipRectI(GPOBJ g, int x, int y, int w, int h, int combine);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, DWORD dx, DWORD dy, int order);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, DWORD angle, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, DWORD sx, DWORD sy, int order);
IMPORT DWORD WINAPI GdipCreateMatrix2(DWORD a, DWORD b, DWORD c, DWORD d, DWORD x, DWORD y, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ m);
IMPORT DWORD WINAPI GdipMultiplyWorldTransform(GPOBJ g, GPOBJ m, int order);

static DWORD source[64 * 9], canvas[96 * 9];
static const DWORD PIX[64] = {0xff52e6b4u, 0xfff2a74du, 0xff269e0du, 0xff651327u, 0xffa6a3a4u, 0xff0c5c7fu, 0xff128b2fu, 0xffd23f08u, 0xff892f90u, 0xff1818e8u, 0xff5d9dc9u, 0xff953198u, 0xff0ed904u, 0xffe8e25du, 0xff81e74eu, 0xff36f675u, 0xff099950u, 0xff1600a3u, 0xff6f0367u, 0xff6b0d54u, 0xff11e20bu, 0xff3d9c17u, 0xff1738f7u, 0xff8d116eu, 0xff6cad4au, 0xff0f21ddu, 0xffd3ac94u, 0xff90c192u, 0xff1fb17cu, 0xfff28c10u, 0xff392630u, 0xffa170b3u, 0xffa09f76u, 0xff953f48u, 0xfff29d0du, 0xff0fd630u, 0xff93bd04u, 0xff95e60au, 0xff658cdau, 0xff0cb1e2u, 0xfff9ebdau, 0xff3898d1u, 0xff0becd7u, 0xff8e8197u, 0xffdbc496u, 0xff2217beu, 0xff4a23d5u, 0xff6b4cb2u, 0xff24ede6u, 0xff8a6a63u, 0xff1e27a1u, 0xff922766u, 0xff4ef8aau, 0xff8f6d05u, 0xffd0eda8u, 0xffae97bau, 0xff2e4415u, 0xff1a61dbu, 0xff94e3bfu, 0xff923a73u, 0xffa38fd5u, 0xff301850u, 0xff5f5572u, 0xff18f135u};
static const DWORD CASES[][3] = {
    {7, 48, 24},
    {7, 60, 30},
    {7, 64, 32},
    {7, 40, 20},
    {7, 41, 20},
    {7, 39, 20},
    {7, 62, 31},
    {7, 63, 32},
    {7, 64, 48},
    {7, 64, 40},
    {6, 48, 24},
    {6, 60, 30},
    {6, 64, 32},
    {6, 40, 20},
    {6, 41, 20},
    {6, 39, 20},
    {6, 62, 31},
    {6, 63, 32},
    {6, 64, 48},
    {6, 64, 40},
};

void entry(void) {
    DWORD token; int c, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (c = 0; c < 20; c++) {
        const DWORD *k = CASES[c];
        GPOBJ from = 0, image = 0, g = 0; DWORD status;
        int sw = (int)k[1], dw = (int)k[2];
        for (i = 0; i < sw * 9; i++) source[i] = PIX[i % sw];
        for (i = 0; i < 96 * 9; i++) canvas[i] = 0xff336699u;
        GdipCreateBitmapFromScan0(sw, 9, sw * 4, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(96, 9, 384, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, (int)k[0]);
        GdipSetCompositingMode(g, 1);
        status = GdipDrawImageRectI(g, from, 2, 0, dw, 9);
        say_hex((DWORD)c); say(" "); say_status(status);
        say(" |"); for (i = 0; i < dw + 4; i++) { say(" "); say_hex(canvas[4 * 96 + i]); }
        end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
