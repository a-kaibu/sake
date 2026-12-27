#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// ImageAttributes の色の行列。呼び方の状態と、行列・拡大縮小・元の範囲・色の並び・種類ごとの指定・灰色の扱いを変えた画素を出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneImageAttributes(GPOBJ attributes, GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesColorMatrix(GPOBJ attributes, int type, int enable, const DWORD *matrix, const DWORD *gray, int flags);

static const DWORD UNIT_M[25] = {0x3f800000,0,0,0,0, 0,0x3f800000,0,0,0, 0,0,0x3f800000,0,0, 0,0,0,0x3f800000,0, 0,0,0,0,0x3f800000};
// 色を反転する。
static const DWORD INVERTED[25] = {0xbf800000,0,0,0,0, 0,0xbf800000,0,0,0, 0,0,0xbf800000,0,0, 0,0,0,0x3f800000,0, 0x3f800000,0x3f800000,0x3f800000,0,0x3f800000};
// 透明な所にも色と不透明度を足す。
static const DWORD PLUS[25] = {0x3f800000,0,0,0,0, 0,0x3f800000,0,0,0, 0,0,0x3f800000,0,0, 0,0,0,0x3f800000,0, 0x3e800000,0,0,0x3f000000,0x3f800000};
// 赤と青を入れ替えて不透明度を半分にする。
static const DWORD SWAPPED[25] = {0,0,0x3f800000,0,0, 0,0x3f800000,0,0,0, 0x3f800000,0,0,0,0, 0,0,0,0x3f000000,0, 0,0,0,0,0x3f800000};

static DWORD source[16], canvas[64];

static void draw(const char *name, DWORD index, GPOBJ attributes, DWORD format, int mode, int sx, int sw, int dx, int dw) {
    GPOBJ from = 0, image = 0, g = 0;
    int i; DWORD status;
    static const DWORD PIXELS[4] = {0xffff8040, 0x80408020, 0x40ffffff, 0xc0102030};
    for (i = 0; i < 4; i++) source[i] = PIXELS[i];
    for (i = 0; i < 64; i++) canvas[i] = 0;
    GdipCreateBitmapFromScan0(4, 1, 16, format, (PIXEL_BYTE *)source, &from);
    GdipCreateBitmapFromScan0(16, 4, 64, 0x26200a, (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipSetInterpolationMode(g, mode);
    status = GdipDrawImageRectRectI(g, from, dx, 0, dw, 1, sx, 0, sw, 1, 2, attributes, 0, 0);
    say(name); say(" "); say_hex(index); say(" "); say_status(status);
    for (i = 0; i < 16; i++) { say(" "); say_hex(canvas[i]); }
    end_line();
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
    GdipDisposeImage(from);
}

// 灰色と灰色でない画素を、旗 `flags` の行列で描く。
static void grays(DWORD flags) {
    static const DWORD PIXELS[7] = {0xff404040, 0xff808081, 0x80c0c0c0, 0xffffffff, 0x40000000, 0xff102030, 0x00404040};
    GPOBJ from = 0, image = 0, g = 0, a = 0;
    int i; DWORD status;
    for (i = 0; i < 7; i++) source[i] = PIXELS[i];
    for (i = 0; i < 64; i++) canvas[i] = 0;
    GdipCreateBitmapFromScan0(7, 1, 28, 0x26200a, (PIXEL_BYTE *)source, &from);
    GdipCreateBitmapFromScan0(8, 1, 32, 0x26200a, (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipCreateImageAttributes(&a);
    status = GdipSetImageAttributesColorMatrix(a, 0, 1, INVERTED, PLUS, (int)flags);
    say("g "); say_hex(flags); say(" "); say_status(status);
    say(" "); say_status(GdipDrawImageRectRectI(g, from, 1, 0, 7, 1, 0, 0, 7, 1, 2, a, 0, 0));
    for (i = 0; i < 8; i++) { say(" "); say_hex(canvas[i]); }
    end_line();
    GdipDisposeImageAttributes(a);
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
    GdipDisposeImage(from);
}

static void say_call(const char *name, DWORD index, DWORD status) { say(name); say(" "); say_hex(index); say(" "); say_status(status); end_line(); }

void entry(void) {
    DWORD token; int i, k, mode, f;
    GPOBJ a = 0, b = 0;
    static const DWORD LAYOUTS[3] = {0x26200a, 0xe200b, 0x22009};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    // 呼び方
    say_call("c", 0, GdipCreateImageAttributes(0));
    say_call("c", 1, GdipCreateImageAttributes(&a));
    say_call("c", 2, GdipDisposeImageAttributes(0));
    say_call("c", 3, GdipSetImageAttributesColorMatrix(0, 0, 1, UNIT_M, 0, 0));
    say_call("c", 4, GdipSetImageAttributesColorMatrix(a, 0, 1, 0, 0, 0));
    say_call("c", 5, GdipSetImageAttributesColorMatrix(a, 0, 0, 0, 0, 0));
    for (i = -1; i <= 7; i++) say_call("t", (DWORD)i, GdipSetImageAttributesColorMatrix(a, i, 1, UNIT_M, 0, 0));
    for (i = -1; i <= 4; i++) say_call("f", (DWORD)i, GdipSetImageAttributesColorMatrix(a, 0, 1, UNIT_M, 0, i));
    say_call("f", 10, GdipSetImageAttributesColorMatrix(a, 0, 1, UNIT_M, UNIT_M, 2));
    say_call("f", 11, GdipSetImageAttributesColorMatrix(a, 0, 1, 0, UNIT_M, 2));
    say_call("c", 6, GdipCloneImageAttributes(0, &b));
    say_call("c", 7, GdipCloneImageAttributes(a, 0));
    say_call("c", 8, GdipDisposeImageAttributes(a));
    say_call("c", 9, GdipCreateImageAttributes(&a));
    say_call("c", 10, GdipSetImageAttributesColorMatrix(a, 7, 0, 0, 0, 0));
    say_call("c", 11, GdipSetImageAttributesColorMatrix(a, 0, 0, 0, 0, 5));
    say_call("c", 12, GdipDisposeImageAttributes(a));
    for (i = 0; i < 3; i++) grays((DWORD)i);
    // 掛ける行列と拡大縮小と元の範囲
    for (k = 0; k < 4; k++) for (mode = 3; mode <= 5; mode += 2) for (f = 0; f < 3; f++) {
        const DWORD *m = k == 0 ? UNIT_M : k == 1 ? INVERTED : k == 2 ? PLUS : SWAPPED;
        GdipCreateImageAttributes(&a);
        GdipSetImageAttributesColorMatrix(a, 0, 1, m, 0, 0);
        draw("s", (DWORD)(k << 8 | mode << 4 | f << 0), a, LAYOUTS[f], mode, 0, 4, 1, 4);
        draw("w", (DWORD)(k << 8 | mode << 4 | f << 0), a, LAYOUTS[f], mode, 0, 4, 1, 11);
        draw("o", (DWORD)(k << 8 | mode << 4 | f << 0), a, LAYOUTS[f], mode, -2, 8, 1, 8);
        draw("u", (DWORD)(k << 8 | mode << 4 | f << 0), a, LAYOUTS[f], mode, 2, 4, 1, 12);
        GdipDisposeImageAttributes(a);
    }
    // 種類ごとの指定の重なり
    for (i = 0; i < 8; i++) {
        GdipCreateImageAttributes(&a);
        if (i & 1) GdipSetImageAttributesColorMatrix(a, 0, 1, INVERTED, 0, 0);
        if (i & 2) GdipSetImageAttributesColorMatrix(a, 1, 1, SWAPPED, 0, 0);
        if (i & 4) GdipSetImageAttributesColorMatrix(a, 1, 0, 0, 0, 0);
        draw("k", (DWORD)i, a, LAYOUTS[0], 5, 0, 4, 1, 4);
        GdipCloneImageAttributes(a, &b);
        draw("l", (DWORD)i, b, LAYOUTS[0], 5, 0, 4, 1, 4);
        GdipDisposeImageAttributes(a);
        GdipDisposeImageAttributes(b);
    }
    GdipCreateImageAttributes(&a);
    GdipSetImageAttributesColorMatrix(a, 0, 1, INVERTED, 0, 0);
    GdipSetImageAttributesColorMatrix(a, 0, 0, 0, 0, 0);
    draw("k", 8, a, LAYOUTS[0], 5, 0, 4, 1, 4);
    GdipDisposeImageAttributes(a);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
