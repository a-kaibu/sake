/* 移動でない変換 (端数の移動・拡大・回転・裏返し) とページの単位の下の網かけ・絵・線のグラデーションの塗り。正解は Windows の出力 (guest/gdipfillw.golden)。 */
#include "gdiplus.h"
#include "gdipbmp.h"

IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateHatchBrush(int style, DWORD fore, DWORD back, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateLineBrushI(const int *a, const int *b, DWORD first, DWORD second, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ g, GPOBJ brush, REAL x, REAL y, REAL w, REAL h);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);

IMPORT DWORD WINAPI GdipRotateLineTransform(GPOBJ brush, REAL angle, int order);
IMPORT DWORD WINAPI GdipScaleLineTransform(GPOBJ brush, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipRotateTextureTransform(GPOBJ brush, REAL angle, int order);
IMPORT DWORD WINAPI GdipScaleTextureTransform(GPOBJ brush, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipRotateWorldTransform(GPOBJ g, REAL angle, int order);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ g, int unit);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ g, REAL scale);
static const DWORD MOVES[7] = {2, 5, 6, 10, 12, 14, 15};
static DWORD canvas[24 * 20];

static void transform(GPOBJ g, int which) {
    switch (which) {
    case 2: GdipTranslateWorldTransform(g, 0x40200000, 0x3fa00000, 0); break;
    case 3: GdipScaleWorldTransform(g, 0x40000000, 0x40000000, 0); break;
    case 4: GdipScaleWorldTransform(g, 0x3fc00000, 0x40000000, 0); break;
    case 5: GdipScaleWorldTransform(g, 0x40000000, 0x40000000, 0); GdipTranslateWorldTransform(g, 0x3fc00000, ONE, 0); break;
    case 7: GdipScaleWorldTransform(g, 0x3f000000, 0x3f000000, 0); break;
    case 6: GdipTranslateWorldTransform(g, 0x41800000, 0, 0); GdipRotateWorldTransform(g, 0x42b40000, 0); break;
    case 10: GdipTranslateWorldTransform(g, 0x40a00000, 0, 0); GdipRotateWorldTransform(g, 0x41f00000, 0); break;
    case 11: GdipRotateWorldTransform(g, 0xc1700000, 0); GdipTranslateWorldTransform(g, 0x40200000, 0x40a00000, 1); break;
    case 12: GdipTranslateWorldTransform(g, 0x41800000, 0, 0); GdipScaleWorldTransform(g, 0xbf800000, ONE, 0); break;
    case 14: GdipSetPageUnit(g, 3); GdipTranslateWorldTransform(g, 0x40000000, ONE, 0); break;
    case 15: GdipSetPageUnit(g, 2); GdipSetPageScale(g, 0x40000000); GdipRotateWorldTransform(g, 0x41700000, 0); break;
    default: break;
    }
}

static void fill(const char *name, DWORD kind, DWORD which, GPOBJ brush) {
    GPOBJ image = 0, g = 0;
    DWORD i, status;
    for (i = 0; i < 24 * 20; i++) canvas[i] = 0xff000000;
    GdipCreateBitmapFromScan0(24, 20, 96, 0x26200a, (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    transform(g, (int)which);
    status = GdipFillRectangle(g, brush, 0x3f800000, 0x3f800000, 0x41000000, 0x40c00000);
    say(name); say(" "); say_dec(kind); say(" "); say_dec(which); say(" "); say_status(status);
    end_line();
    for (i = 0; i < 20; i++) {
        DWORD x;
        say(" row"); say_dec(i);
        for (x = 0; x < 24; x++) { say(" "); say_hex(canvas[i * 24 + x]); }
        end_line();
    }
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
}

void entry(void) {
    static const int A[2] = {0, 0}, B[2] = {8, 0}, C[2] = {5, 3};
    DWORD token, k, w;
    GPOBJ brushes[9], texture;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipfillw: start\r\n");
    token = gp_start();
    texture = new_bitmap(4, 3, 0x26200a);
    for (k = 0; k < 12; k++) GdipBitmapSetPixel(texture, (int)(k % 4u), (int)(k / 4u), 0xff000000u | k * 0x15090bu);
    GdipCreateHatchBrush(6, 0xffff0000, 0xff00ff00, &brushes[0]);
    GdipCreateTexture(texture, 0, &brushes[1]);
    GdipCreateTexture(texture, 3, &brushes[2]);
    GdipCreateLineBrushI(A, B, 0xff000000, 0xffffffff, 0, &brushes[3]);
    GdipCreateLineBrushI(A, C, 0xffff0000, 0xff0000ff, 3, &brushes[4]);
    GdipCreateLineBrushI(A, B, 0xff000000, 0xffffffff, 0, &brushes[5]);
    GdipRotateLineTransform(brushes[5], 0x41f00000, 0);
    GdipCreateLineBrushI(A, C, 0xff000000, 0x80ffffff, 0, &brushes[6]);
    GdipScaleLineTransform(brushes[6], 0x3fa66666, 0x3f333333, 0);
    GdipCreateTexture(texture, 0, &brushes[7]);
    GdipScaleTextureTransform(brushes[7], 0x3fc00000, 0x3fc00000, 0);
    GdipCreateTexture(texture, 4, &brushes[8]);
    GdipRotateTextureTransform(brushes[8], 0x41a00000, 0);
    for (k = 0; k < 9; k++) for (w = 0; w < 7; w++) fill("fill", k, MOVES[w], brushes[k]);
    GdiplusShutdown(token);
    say("gdipfillw: end\r\n");
    gp_flush();
    ExitProcess(42);
}
