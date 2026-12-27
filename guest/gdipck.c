#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
// ImageAttributes の色のキー (透過色)。呼び方の状態と、色の並び・色の行列との順・拡大縮小・種類ごとの指定を変えた画素を出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipDrawImageRectRectI(GPOBJ g, GPOBJ image, int dx, int dy, int dw, int dh, int sx, int sy, int sw, int sh, int unit, GPOBJ attributes, void *callback, void *data);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneImageAttributes(GPOBJ attributes, GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesColorMatrix(GPOBJ attributes, int type, int enable, const DWORD *matrix, const DWORD *gray, int flags);

IMPORT DWORD WINAPI GdipSetImageAttributesColorKeys(GPOBJ attributes, int type, int enable, DWORD low, DWORD high);
static const DWORD INVERTED[25] = {0xbf800000,0,0,0,0, 0,0xbf800000,0,0,0, 0,0,0xbf800000,0,0, 0,0,0,0x3f800000,0, 0x3f800000,0x3f800000,0x3f800000,0,0x3f800000};
/* 半透明の下地 */
static DWORD source[16], canvas[64];
static const DWORD PIXELS[8] = {0xff404040, 0xff303030, 0xff505050, 0xff2f4040, 0xff404051, 0x80404040, 0x00404040, 0xffc0c0c0};

static void draw(const char *name, DWORD index, GPOBJ attributes, DWORD format, int mode, int dw, DWORD back) {
    GPOBJ from = 0, image = 0, g = 0;
    int i; DWORD status;
    for (i = 0; i < 8; i++) source[i] = PIXELS[i];
    for (i = 0; i < 64; i++) canvas[i] = back;
    GdipCreateBitmapFromScan0(8, 1, 32, format, (PIXEL_BYTE *)source, &from);
    GdipCreateBitmapFromScan0(16, 4, 64, 0x26200a, (PIXEL_BYTE *)canvas, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipSetInterpolationMode(g, mode);
    status = GdipDrawImageRectRectI(g, from, 0, 0, dw, 1, 0, 0, 8, 1, 2, attributes, 0, 0);
    say(name); say(" "); say_hex(index); say(" "); say_status(status);
    for (i = 0; i < 16; i++) { say(" "); say_hex(canvas[i]); }
    end_line();
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
    GdipDisposeImage(from);
}
static const DWORD KEYS[10][2] = {
    {0x00303030, 0x00505050}, {0xff303030, 0xff505050}, {0x00404040, 0x00404040}, {0xff404040, 0xff404040}, {0x80404040, 0x80404040},
    {0x00505050, 0x00303030}, {0x00000000, 0x00ffffff}, {0x00303030, 0x00504f50}, {0x00c0c0c0, 0x00c0c0c0}, {0x00404040, 0x00c0c0c0},
};
void entry(void) {
    DWORD token; int k, f;
    GPOBJ a = 0, b = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    SetLastError(MARK);
    say("null "); say_status(GdipSetImageAttributesColorKeys(0, 0, 1, 0, 0)); end_line();
    GdipCreateImageAttributes(&a);
    for (k = -1; k < 7; k++) { say("type "); say_hex((DWORD)k); say(" "); say_status(GdipSetImageAttributesColorKeys(a, k, 1, 0, 0xffffff)); say(" "); say_status(GdipSetImageAttributesColorKeys(a, k, 0, 0, 0)); end_line(); }
    say("order "); say_status(GdipSetImageAttributesColorKeys(a, 0, 1, 0x505050, 0x303030)); say(" "); say_status(GdipSetImageAttributesColorKeys(a, 0, 1, 0x000050, 0x505000)); end_line();
    GdipDisposeImageAttributes(a);
    for (k = 0; k < 10; k++) {
        GdipCreateImageAttributes(&a);
        GdipSetImageAttributesColorKeys(a, 0, 1, KEYS[k][0], KEYS[k][1]);
        draw("argb", k, a, 0x26200a, 5, 8, 0);
        draw("back", k, a, 0x26200a, 5, 8, 0xff102030);
        draw("rgb", k, a, 0x22009, 5, 8, 0);
        draw("pargb", k, a, 0xe200b, 5, 8, 0);
        GdipDisposeImageAttributes(a);
    }
    /* 拡大縮小との順 */
    GdipCreateImageAttributes(&a);
    GdipSetImageAttributesColorKeys(a, 0, 1, 0x303030, 0x505050);
    for (k = 3; k <= 16; k += 13) { draw("near", k, a, 0x26200a, 5, k, 0); draw("bilin", k, a, 0x26200a, 3, k, 0); }
    /* 色の行列との順: 反転した後の色がキーに入るか */
    for (f = 0; f < 2; f++) {
        GPOBJ m = 0;
        GdipCreateImageAttributes(&m);
        GdipSetImageAttributesColorMatrix(m, 0, 1, INVERTED, 0, 0);
        GdipSetImageAttributesColorKeys(m, 0, 1, f ? 0xbfbfbf : 0x404040, f ? 0xbfbfbf : 0x404040);
        draw("matrix", f, m, 0x26200a, 5, 8, 0);
        GdipDisposeImageAttributes(m);
    }
    /* 種類ごと: 絵の種類の指定と既定の指定 */
    GdipDisposeImageAttributes(a);
    GdipCreateImageAttributes(&a);
    GdipSetImageAttributesColorKeys(a, 1, 1, 0x505050, 0x505050);
    GdipSetImageAttributesColorKeys(a, 0, 1, 0x303030, 0x303030);
    draw("both", 0, a, 0x26200a, 5, 8, 0);
    GdipSetImageAttributesColorKeys(a, 1, 0, 0, 0);
    draw("off", 0, a, 0x26200a, 5, 8, 0);
    GdipDisposeImageAttributes(a);
    GdipCreateImageAttributes(&a);
    GdipSetImageAttributesColorKeys(a, 0, 1, 0x303030, 0x303030);
    GdipSetImageAttributesColorMatrix(a, 1, 1, INVERTED, 0, 0);
    draw("mixed", 0, a, 0x26200a, 5, 8, 0);
    GdipCreateImageAttributes(&b);
    GdipSetImageAttributesColorKeys(b, 1, 1, 0x303030, 0x303030);
    GdipSetImageAttributesColorMatrix(b, 0, 1, INVERTED, 0, 0);
    draw("mixed", 1, b, 0x26200a, 5, 8, 0);
    GPOBJ c = 0;
    GdipCloneImageAttributes(b, &c);
    draw("clone", 0, c, 0x26200a, 5, 8, 0);
    /* 透明になった画素に、不透明度を足す行列は掛かるか */
    {
        static const DWORD ADDED[25] = {0x3f800000,0,0,0,0, 0,0x3f800000,0,0,0, 0,0,0x3f800000,0,0, 0,0,0,0x3f800000,0, 0x3e800000,0,0,0x3f000000,0x3f800000};
        GPOBJ m = 0;
        GdipCreateImageAttributes(&m);
        GdipSetImageAttributesColorMatrix(m, 0, 1, ADDED, 0, 0);
        GdipSetImageAttributesColorKeys(m, 0, 1, 0x404040, 0x404040);
        draw("added", 0, m, 0x26200a, 5, 8, 0);
        say("disorder "); say_status(GdipSetImageAttributesColorKeys(m, 0, 0, 0x505050, 0x303030)); end_line();
        draw("added", 1, m, 0x26200a, 5, 8, 0);
        GdipDisposeImageAttributes(m);
    }
    /* 16 ビットの元の色は 8 ビットに広げた値で比べる */
    for (k = 0; k < 6; k++) {
        static const unsigned short WIDE[4] = {0x8410, 0x8411, 0xc618, 0x4208};
        static const DWORD ON[6] = {0x848284, 0x808080, 0x848200, 0x080084, 0x0c008c, 0x08008c};
        static unsigned short narrow[4];
        static const DWORD WIDE_FORMATS[2] = {0x21006, 0x61007};
        for (f = 0; f < 2; f++) {
            GPOBJ m = 0, from = 0, image = 0, g = 0;
            int i;
            for (i = 0; i < 4; i++) narrow[i] = WIDE[i];
            for (i = 0; i < 64; i++) canvas[i] = 0;
            GdipCreateImageAttributes(&m);
            GdipSetImageAttributesColorKeys(m, 0, 1, ON[k], ON[k]);
            GdipCreateBitmapFromScan0(4, 1, 8, WIDE_FORMATS[f], (PIXEL_BYTE *)narrow, &from);
            GdipCreateBitmapFromScan0(16, 4, 64, 0x26200a, (PIXEL_BYTE *)canvas, &image);
            GdipGetImageGraphicsContext(image, &g);
            GdipSetInterpolationMode(g, 5);
            say("wide "); say_hex((DWORD)(k << 4 | f)); say(" "); say_status(GdipDrawImageRectRectI(g, from, 0, 0, 4, 1, 0, 0, 4, 1, 2, m, 0, 0));
            for (i = 0; i < 4; i++) { say(" "); say_hex(canvas[i]); }
            end_line();
            GdipDeleteGraphics(g);
            GdipDisposeImage(image);
            GdipDisposeImage(from);
            GdipDisposeImageAttributes(m);
        }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
