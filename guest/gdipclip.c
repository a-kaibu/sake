/*
 * GDI+ の切り抜きを確かめる。組み合わせ方ごとの塗った画素 (行ごとの列の位置と値の和)、端数のある長方形、
 * 変換の下で設定した切り抜き、ずらし、保存と入れ物、切り抜きの中の文字、範囲と空かの問い合わせを出す。
 */
#define OUT_HELD 32768
#include "gdiplus.h"
#include "gdipbmp.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipSaveGraphics(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipRestoreGraphics(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipBeginContainer2(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipEndContainer(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipSetClipRect(GPOBJ g, REAL x, REAL y, REAL w, REAL h, int mode);
IMPORT DWORD WINAPI GdipSetClipRectI(GPOBJ g, int x, int y, int w, int h, int mode);
IMPORT DWORD WINAPI GdipResetClip(GPOBJ g);
IMPORT DWORD WINAPI GdipTranslateClip(GPOBJ g, REAL x, REAL y);
IMPORT DWORD WINAPI GdipGetClipBounds(GPOBJ g, REAL *r);
IMPORT DWORD WINAPI GdipGetVisibleClipBounds(GPOBJ g, REAL *r);
IMPORT DWORD WINAPI GdipIsClipEmpty(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipIsVisibleClipEmpty(GPOBJ g, int *v);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD c, GPOBJ *b);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ g, GPOBJ b, REAL x, REAL y, REAL w, REAL h);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD c, REAL w, int unit, GPOBJ *p);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ p, int x1, int y1, int x2, int y2);
IMPORT DWORD WINAPI GdipCreateFontFamilyFromName(const unsigned short *name, GPOBJ collection, GPOBJ *family);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipDeleteFont(GPOBJ font);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int v);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const unsigned short *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
static GPOBJ g, image, brush, pen;
static DWORD pixels[256];
static void num(DWORD v) { say(" "); say_hex(v); }
static void wipe(void) { int i; for (i = 0; i < 256; i++) pixels[i] = 0; }
/* 画素の列の位置と、行ごとの値の和 */
static void draw(const char *tag) {
    int x, y;
    wipe();
    say(tag); say(" "); say_status(GdipFillRectangle(g, brush, 0, 0, 0x41800000, 0x41800000));
    for (y = 0; y < 16; y++) { DWORD bits = 0, sum = 0; for (x = 0; x < 16; x++) { DWORD p = pixels[y * 16 + x]; if (p) bits |= 1u << x; sum = sum * 31 + p; } num(bits); num(sum); }
    end_line();
}
/* 切り抜きの端が横切らない線 */
static void stroke(const char *tag, int x0, int y0, int x1, int y1) {
    int x, y;
    wipe();
    say(tag); say(" "); say_status(GdipDrawLineI(g, pen, x0, y0, x1, y1));
    for (y = 0; y < 16; y++) { DWORD bits = 0; for (x = 0; x < 16; x++) if (pixels[y * 16 + x]) bits |= 1u << x; num(bits); }
    end_line();
}
static void show(const char *tag, DWORD st) {
    REAL r[4] = {1, 2, 3, 4};
    int e = 7, v = 7, i;
    say(tag); say(" "); say_status(st);
    say(" bounds "); say_status(GdipGetClipBounds(g, r)); for (i = 0; i < 4; i++) num(r[i]);
    say(" visible "); say_status(GdipGetVisibleClipBounds(g, r)); for (i = 0; i < 4; i++) num(r[i]);
    GdipIsClipEmpty(g, &e); GdipIsVisibleClipEmpty(g, &v); num((DWORD)e); num((DWORD)v);
    end_line();
}
void entry(void) {
    DWORD token = gp_start();
    DWORD a = 0, i, mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GdipCreateBitmapFromScan0(16, 16, 64, 0x26200a, (PIXEL_BYTE *)pixels, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipCreateSolidFill(0xffffffff, &brush);
    GdipCreatePen1(0xffffffff, 0x3f800000, 0, &pen);
    show("fresh", 0);
    show("null-g", GdipSetClipRectI(NULL, 1, 1, 2, 2, 0));
    show("bad-mode", GdipSetClipRectI(g, 1, 1, 2, 2, 6));
    show("set", GdipSetClipRectI(g, 2, 3, 8, 6, 0)); draw("set"); stroke("set-inside", 4, 4, 8, 7); stroke("set-apart", 0, 12, 9, 15);
    show("intersect", GdipSetClipRectI(g, 5, 1, 8, 5, 1)); draw("intersect");
    show("union", GdipSetClipRectI(g, 1, 10, 4, 3, 2)); draw("union");
    show("xor", GdipSetClipRectI(g, 4, 2, 6, 10, 3)); draw("xor");
    show("exclude", GdipSetClipRectI(g, 6, 3, 2, 8, 4)); draw("exclude");
    show("complement", GdipSetClipRectI(g, 0, 0, 12, 12, 5)); draw("complement");
    show("reset", GdipResetClip(g)); draw("reset");
    for (mode = 0; mode < 6; mode++) {
        GdipResetClip(g);
        show("from-all", GdipSetClipRectI(g, 3, 3, 5, 5, (int)mode)); draw("from-all");
    }
    GdipResetClip(g);
    show("empty", GdipSetClipRectI(g, 3, 3, 0, 5, 0)); draw("empty");
    GdipResetClip(g);
    {
        static const REAL F4[6][4] = {
            {0x3fc00000, 0x40200000, 0x40a00000, 0x40b00000}, /* 1.5 2.5 5 5.5 */
            {0x3fa00000, 0x3fa00000, 0x40980000, 0x40980000}, /* 1.25 1.25 4.75 4.75 */
            {0x3fe00000, 0x3fe00000, 0x40700000, 0x40700000}, /* 1.75 1.75 3.75 3.75 */
            {0x40000000, 0x40000000, 0x3f19999a, 0x3f19999a}, /* 2 2 .6 .6 */
            {0xbfc00000, 0xbf000000, 0x40a00000, 0x40a00000}, /* -1.5 -.5 5 5 */
            {0x40533333, 0x40b9999a, 0x40d33333, 0x40133333}, /* 3.3 5.8 6.6 2.3 */
        };
        for (i = 0; i < 6; i++) {
            show("frac", GdipSetClipRect(g, F4[i][0], F4[i][1], F4[i][2], F4[i][3], 0)); draw("frac");
            GdipSetSmoothingMode(g, 4); draw("frac-aa"); GdipSetSmoothingMode(g, 3);
        }
    }
    /* 変換の下で設定した切り抜きは装置に固定される */
    GdipResetClip(g);
    GdipTranslateWorldTransform(g, 0x40000000, 0x40400000, 0);
    show("t-set", GdipSetClipRectI(g, 1, 1, 6, 6, 0)); draw("t-set");
    GdipResetWorldTransform(g);
    show("t-reset", 0); draw("t-reset");
    GdipScaleWorldTransform(g, 0x40000000, 0x3f000000, 0);
    show("s-shown", 0);
    GdipResetWorldTransform(g);
    show("tclip", GdipTranslateClip(g, 0x40400000, 0x3fc00000)); draw("tclip");
    GdipResetClip(g);
    show("tclip-inf", GdipTranslateClip(g, 0x40400000, 0x3fc00000)); draw("tclip-inf");
    GdipSetClipRectI(g, 2, 2, 8, 8, 0);
    GdipSaveGraphics(g, &a);
    GdipSetClipRectI(g, 4, 4, 2, 2, 1);
    show("in-save", 0); draw("in-save");
    GdipRestoreGraphics(g, a);
    show("restored", 0); draw("restored");
    GdipBeginContainer2(g, &a);
    show("container", 0); draw("container");
    show("container-set", GdipSetClipRectI(g, 0, 0, 16, 5, 0)); draw("container-set");
    GdipEndContainer(g, a);
    show("ended", 0); draw("ended");
    say("null-out "); say_status(GdipGetClipBounds(g, NULL)); say(" "); say_status(GdipGetVisibleClipBounds(g, NULL));
    say(" "); say_status(GdipIsClipEmpty(g, NULL)); say(" "); say_status(GdipIsVisibleClipEmpty(g, NULL)); end_line();
    GdipResetClip(g);
    GdipTranslateWorldTransform(g, 0x40000000, 0x40400000, 0);
    show("t-infinite", 0);
    GdipResetWorldTransform(g);
    {
        GPOBJ family = NULL, font = NULL;
        static const REAL AT[4] = {0, 0, 0, 0};
        int y, x, hint;
        GdipCreateFontFamilyFromName(u"MS Gothic", NULL, &family);
        GdipCreateFont(family, 0x41600000, 0, 2, &font);
        GdipSetClipRectI(g, 2, 3, 5, 6, 0);
        GdipSetTextRenderingHint(g, 1);
        GdipDrawString(g, u"A", -1, font, AT, NULL, brush);
        show("text-exclude", GdipSetClipRectI(g, 3, 5, 2, 2, 4));
        for (hint = 1; hint <= 4; hint++) {
            GdipSetTextRenderingHint(g, hint);
            wipe();
            say("text "); say_status(GdipDrawString(g, u"Ag\u6f22", -1, font, AT, NULL, brush));
            for (y = 0; y < 16; y++) { DWORD bits = 0, sum = 0; for (x = 0; x < 16; x++) { DWORD p = pixels[y * 16 + x]; if (p) bits |= 1u << x; sum = sum * 31 + p; } num(bits); num(sum); }
            end_line();
        }
        GdipDeleteFont(font);
    }
    GdipDeleteGraphics(g);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
