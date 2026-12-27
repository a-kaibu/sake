#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// ImageAttributes の折り返し指定。呼び方の状態と、折り返し方・外の色・拡大縮小・補間・元の範囲を変えた画素を出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneImageAttributes(GPOBJ attributes, GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesColorMatrix(GPOBJ attributes, int type, int enable, const DWORD *matrix, const DWORD *gray, int flags);

IMPORT DWORD WINAPI GdipSetImageAttributesColorKeys(GPOBJ attributes, int type, int enable, DWORD low, DWORD high);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int wrap, DWORD color, int clamp);
static DWORD source[64], canvas[256];
static const DWORD PIXELS[12] = {0xffff0000, 0xff00ff00, 0xff0000ff, 0xffffffff, 0xff808000, 0x80008080, 0xff400040, 0xff202020, 0xff102030, 0xffa0b0c0, 0x40ff00ff, 0xff000000};

static void draw(const char *name, DWORD index, GPOBJ attributes, int mode, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh) {
    GPOBJ from = 0, image = 0, g = 0;
    int i; DWORD status;
    for (i = 0; i < 12; i++) source[i] = PIXELS[i];
    for (i = 0; i < 256; i++) canvas[i] = 0;
    GdipCreateBitmapFromScan0(4, 3, 16, 0x26200a, (PIXEL_BYTE *)source, &from);
    GdipCreateBitmapFromScan0(16, 16, 64, 0x26200a, (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipSetInterpolationMode(g, mode);
    status = GdipDrawImageRectRectI(g, from, dx, dy, dw, dh, sx, sy, sw, sh, 2, attributes, 0, 0);
    say(name); say(" "); say_hex(index); say(" "); say_status(status);
    for (i = 0; i < 256; i++) if (canvas[i]) { say(" "); say_hex((DWORD)i); say(":"); say_hex(canvas[i]); }
    end_line();
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
    GdipDisposeImage(from);
}
void entry(void) {
    DWORD token; int k, w;
    GPOBJ a = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    say("null "); say_status(GdipSetImageAttributesWrapMode(0, 0, 0, 0)); end_line();
    GdipCreateImageAttributes(&a);
    for (k = -1; k < 7; k++) { say("wrap "); say_hex((DWORD)k); say(" "); say_status(GdipSetImageAttributesWrapMode(a, k, 0, 0)); say(" "); say_status(GdipSetImageAttributesWrapMode(a, 0, 0, k)); end_line(); }
    GdipDisposeImageAttributes(a);
    for (w = 0; w < 6; w++) {
        GdipCreateImageAttributes(&a);
        if (w < 5) GdipSetImageAttributesWrapMode(a, w, 0x80ff00ff, 0);
        for (k = 3; k <= 5; k += 2) {
            draw("same", w * 16 + k, a, k, 2, 2, 4, 3, 0, 0, 4, 3);
            draw("twice", w * 16 + k, a, k, 2, 2, 8, 6, 0, 0, 4, 3);
            draw("odd", w * 16 + k, a, k, 1, 1, 11, 7, 0, 0, 4, 3);
            draw("outside", w * 16 + k, a, k, 1, 1, 8, 7, -2, -1, 8, 7);
            /* 最近傍で元の範囲が絵の一部のときに範囲の外の行へ出る形は、規則が分かっていないので折り返し無しだけ */
            if (k == 3 || w == 5) draw("partly", w * 16 + k, a, k, 1, 1, 9, 9, 1, 1, 2, 2);
            draw("small", w * 16 + k, a, k, 3, 3, 3, 2, 0, 0, 4, 3);
        }
        GdipDisposeImageAttributes(a);
    }
    /* 範囲の外の値の折り返し方、clamp の引数、色のキーと色の行列との関係、写し */
    for (w = -1; w < 7; w += 1) {
        if (w >= 0 && w < 5) continue;
        GdipCreateImageAttributes(&a);
        GdipSetImageAttributesWrapMode(a, w, 0x80ff00ff, 0);
        draw("bad", (DWORD)w, a, 3, 1, 1, 8, 7, -2, -1, 8, 7);
        GdipDisposeImageAttributes(a);
    }
    for (w = 0; w < 6; w += 4) {
        GPOBJ b = 0;
        GdipCreateImageAttributes(&a);
        GdipSetImageAttributesWrapMode(a, w, 0x80ff00ff, 1);
        draw("clamp", (DWORD)w, a, 3, 1, 1, 8, 7, -2, -1, 8, 7);
        GdipCloneImageAttributes(a, &b);
        draw("clone", (DWORD)w, b, 3, 1, 1, 8, 7, -2, -1, 8, 7);
        GdipSetImageAttributesColorKeys(a, 0, 1, 0xff00ff, 0xff00ff);
        draw("keyed", (DWORD)w, a, 3, 1, 1, 8, 7, -2, -1, 8, 7);
        GdipSetImageAttributesColorKeys(a, 0, 0, 0, 0);
        {
            static const DWORD INV[25] = {0xbf800000,0,0,0,0, 0,0xbf800000,0,0,0, 0,0,0xbf800000,0,0, 0,0,0,0x3f800000,0, 0x3f800000,0x3f800000,0x3f800000,0,0x3f800000};
            GdipSetImageAttributesColorMatrix(a, 0, 1, INV, 0, 0);
        }
        draw("invert", (DWORD)w, a, 3, 1, 1, 8, 7, -2, -1, 8, 7);
        GdipDisposeImageAttributes(a);
        GdipDisposeImageAttributes(b);
    }
    /* 画像の外にだけ出る範囲 */
    GdipCreateImageAttributes(&a);
    GdipSetImageAttributesWrapMode(a, 3, 0, 0);
    for (k = 3; k <= 5; k += 2) {
        draw("far", k, a, k, 0, 0, 16, 16, -7, -5, 16, 16);
        if (k == 3) draw("fartwice", k, a, k, 0, 0, 16, 16, 9, 7, 8, 8);
    }
    GdipDisposeImageAttributes(a);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
