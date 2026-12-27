#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// 高品質の補間で伸び縮みする GdipDrawImage の系統。大きさ、位置、合成の仕方、半透明の元、切り抜きを変えて描き、
// 絵の全画素のハッシュと、一行と一列を出す。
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

static DWORD source[35], canvas[24 * 24];
static const DWORD PIX[2][35] = {{0xfff7aa43u, 0xff4ff61eu, 0xffcd56adu, 0xff4c74a4u, 0xff533e20u, 0xff3114a8u, 0xfffef465u, 0xfff78d79u, 0xffe2d7e9u, 0xff5f49f2u, 0xff45c71eu, 0xff88e310u, 0xff65fae6u, 0xff4b0948u, 0xffa133b1u, 0xff76f0b4u, 0xff977b70u, 0xffd38f0au, 0xff88caf7u, 0xff6f69e8u, 0xff9d4ce6u, 0xff0bd702u, 0xff894391u, 0xfff57fa9u, 0xffc3f7d2u, 0xff66b837u, 0xff5830dbu, 0xffb88f92u, 0xff7a4750u, 0xffa4e2b5u, 0xfff716c6u, 0xff498744u, 0xffd63abeu, 0xfff58ccdu, 0xff6958fdu},
{0x8e9f7f9du, 0xb88062f1u, 0xf5d38680u, 0xace3ca83u, 0xf56e5393u, 0xda97fa80u, 0x42351e6eu, 0xdbcceb43u, 0x41483337u, 0xdd771fceu, 0x503c14afu, 0x6c5d1484u, 0x15ff355bu, 0x17b76878u, 0x4ab1016cu, 0x5b4e241du, 0xacee0cfbu, 0x1c32149u, 0x55b59469u, 0x6fac33a8u, 0x7c63fa29u, 0xf490fc43u, 0x64135548u, 0x8b5af321u, 0x4656c0cbu, 0xaa59d208u, 0x1cceb371u, 0xe8a4a067u, 0xc5bd4486u, 0xc1dff107u, 0x43fdd202u, 0xf6197c0eu, 0x5a270308u, 0xb7d4f68fu, 0xa181a49du},
};
static const DWORD CASES[72][8] = {
    {6, 16, 19, 7, 6, 1, 1, 0},
    {7, 18, 20, (DWORD)-3, (DWORD)-4, 1, 0, 0},
    {2, 5, 16, (DWORD)-2, (DWORD)-4, 0, 0, 0},
    {6, 21, 14, 1, 4, 0, 0, 0},
    {7, 18, 4, (DWORD)-6, (DWORD)-6, 0, 0, 0},
    {2, 21, 2, 6, 1, 1, 1, 1},
    {6, 20, 8, 2, (DWORD)-3, 1, 1, 0},
    {7, 2, 23, (DWORD)-5, 1, 1, 1, 0},
    {2, 19, 4, 5, (DWORD)-2, 1, 0, 0},
    {6, 18, 11, (DWORD)-6, (DWORD)-5, 0, 1, 0},
    {7, 5, 11, 0, (DWORD)-5, 0, 0, 0},
    {2, 8, 8, (DWORD)-6, 1, 1, 1, 1},
    {6, 15, 4, 3, 4, 0, 1, 0},
    {7, 12, 4, (DWORD)-2, (DWORD)-1, 0, 1, 0},
    {2, 5, 6, (DWORD)-3, 5, 0, 0, 0},
    {6, 3, 16, 6, 1, 0, 0, 0},
    {7, 16, 18, (DWORD)-3, 5, 0, 1, 0},
    {2, 22, 14, (DWORD)-5, 0, 1, 0, 1},
    {6, 2, 10, 7, 6, 1, 0, 0},
    {7, 8, 7, 0, 7, 0, 0, 0},
    {2, 6, 8, 1, (DWORD)-2, 0, 1, 0},
    {6, 11, 14, (DWORD)-5, (DWORD)-5, 0, 0, 0},
    {7, 20, 22, (DWORD)-3, (DWORD)-6, 1, 1, 0},
    {2, 21, 16, (DWORD)-4, 3, 1, 0, 1},
    {6, 14, 7, 4, (DWORD)-4, 1, 0, 0},
    {7, 21, 9, 5, (DWORD)-3, 0, 0, 0},
    {2, 23, 14, 1, 3, 0, 1, 0},
    {6, 3, 5, (DWORD)-5, (DWORD)-6, 1, 0, 0},
    {7, 14, 10, 0, 7, 1, 1, 0},
    {2, 18, 7, 5, (DWORD)-5, 0, 0, 1},
    {6, 17, 19, 4, 7, 0, 1, 0},
    {7, 8, 8, 5, (DWORD)-6, 0, 1, 0},
    {2, 15, 16, (DWORD)-3, (DWORD)-6, 0, 0, 0},
    {6, 11, 13, 2, 3, 0, 0, 0},
    {7, 13, 6, 1, (DWORD)-1, 0, 0, 0},
    {2, 2, 17, (DWORD)-1, 5, 1, 0, 1},
    {6, 2, 21, 4, (DWORD)-5, 1, 0, 0},
    {7, 11, 12, (DWORD)-4, (DWORD)-5, 0, 1, 0},
    {2, 19, 13, 5, (DWORD)-6, 0, 1, 0},
    {6, 13, 4, 4, 1, 0, 1, 0},
    {7, 2, 17, 3, (DWORD)-6, 1, 1, 0},
    {2, 20, 2, 3, (DWORD)-5, 0, 0, 1},
    {6, 22, 5, (DWORD)-2, 0, 1, 1, 0},
    {7, 20, 16, 1, 1, 0, 0, 0},
    {2, 11, 21, (DWORD)-5, 1, 0, 0, 0},
    {6, 5, 17, 6, 3, 1, 1, 0},
    {7, 2, 13, (DWORD)-2, (DWORD)-4, 0, 0, 0},
    {2, 12, 23, 1, 1, 0, 1, 1},
    {6, 14, 23, (DWORD)-2, (DWORD)-3, 1, 0, 0},
    {7, 8, 14, (DWORD)-3, 3, 1, 0, 0},
    {2, 6, 6, 1, (DWORD)-1, 0, 0, 0},
    {6, 10, 7, (DWORD)-5, 1, 1, 1, 0},
    {7, 8, 15, 0, 4, 1, 1, 0},
    {2, 21, 16, (DWORD)-1, (DWORD)-5, 0, 1, 1},
    {6, 21, 3, 4, 5, 1, 1, 0},
    {7, 11, 22, 6, 3, 0, 0, 0},
    {2, 14, 16, (DWORD)-3, (DWORD)-6, 1, 0, 0},
    {6, 6, 3, 4, (DWORD)-5, 1, 0, 0},
    {7, 22, 19, 4, 4, 1, 0, 0},
    {2, 23, 8, (DWORD)-3, 7, 1, 1, 1},
    {6, 7, 2, 6, 1, 0, 0, 0},
    {7, 9, 10, 6, (DWORD)-1, 0, 1, 0},
    {2, 9, 4, 0, 5, 1, 0, 0},
    {6, 16, 16, (DWORD)-3, 4, 0, 1, 0},
    {7, 19, 20, 4, 2, 1, 1, 0},
    {2, 12, 22, (DWORD)-3, (DWORD)-5, 0, 0, 1},
    {6, 9, 14, (DWORD)-5, (DWORD)-2, 1, 1, 0},
    {7, 2, 13, 2, (DWORD)-5, 0, 1, 0},
    {2, 12, 19, 0, 6, 1, 1, 0},
    {6, 2, 8, 6, 7, 0, 1, 0},
    {7, 3, 7, 2, (DWORD)-1, 0, 1, 0},
    {2, 6, 18, 5, 2, 1, 1, 1},
};
void entry(void) {
    DWORD token; int c, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (c = 0; c < 72; c++) {
        const DWORD *k = CASES[c];
        GPOBJ from = 0, image = 0, g = 0; DWORD status, hash = 0x811c9dc5u;
        for (i = 0; i < 35; i++) source[i] = PIX[k[6]][i];
        for (i = 0; i < 576; i++) canvas[i] = 0xff000000u;
        GdipCreateBitmapFromScan0(7, 5, 28, 0x26200a, (PIXEL_BYTE *)source, &from);
        GdipCreateBitmapFromScan0(24, 24, 96, 0x26200a, (PIXEL_BYTE *)canvas, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipSetInterpolationMode(g, (int)k[0]);
        GdipSetCompositingMode(g, (int)k[5]);
        if (k[7]) GdipSetClipRectI(g, 3, 2, 15, 17, 0);
        status = GdipDrawImageRectI(g, from, (int)k[3], (int)k[4], (int)k[1], (int)k[2]);
        say_hex((DWORD)c); say(" "); say_status(status);
        for (i = 0; i < 576; i++) hash = (hash ^ canvas[i]) * 0x01000193u;
        say(" "); say_hex(hash);
        say(" |"); for (i = 0; i < 24; i++) { say(" "); say_hex(canvas[7 * 24 + i]); }
        say(" |"); for (i = 0; i < 24; i++) { say(" "); say_hex(canvas[i * 24 + 7]); }
        end_line();
        GdipDeleteGraphics(g);
        GdipDisposeImage(image);
        GdipDisposeImage(from);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
