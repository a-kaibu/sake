/* SourceCopy の下の文字の画素を測る。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdipfam.h"

IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFromHDC(void *dc, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateLineBrushI(const int *from, const int *to, DWORD first, DWORD second, int wrap, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreateHatchBrush(int style, DWORD fore, DWORD back, GPOBJ *brush);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipGetCompositingMode(GPOBJ g, int *mode);
IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ g, int quality);
IMPORT DWORD WINAPI GdipGraphicsClear(GPOBJ g, DWORD color);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ g, GPOBJ brush, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipFillRectangle(GPOBJ g, GPOBJ brush, REAL x, REAL y, REAL w, REAL h);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x0, int y0, int x1, int y1);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int hint);
IMPORT DWORD WINAPI GdipSaveGraphics(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipRestoreGraphics(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipBeginContainer2(GPOBJ g, DWORD *state);
IMPORT DWORD WINAPI GdipEndContainer(GPOBJ g, DWORD state);
IMPORT DWORD WINAPI GdipSetClipRectI(GPOBJ g, int x, int y, int w, int h, int combine);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, void *section, DWORD offset);
IMPORT void *WINAPI SelectObject(void *dc, void *object);


static void number(const char *name, DWORD value) { say(name); say_hex(value); }

IMPORT DWORD WINAPI GdipSetClipRectI(GPOBJ g, int x, int y, int w, int h, int combine);
static void draw(const U16 *face, int size, int style, int hint, const U16 *word, REAL left, REAL top, int clip) {
    GPOBJ family = 0, font = 0, format = 0, image = new_bitmap(64, 48, ARGB), g = 0, brush = 0;
    REAL rect[4] = {0, 0, 0, 0};
    DWORD status, color = 0, hash = 2166136261u, count = 0;
    int x;
    rect[0] = left; rect[1] = top;
    GdipCreateFontFamilyFromName(face, 0, &family);
    GdipCreateFont(family, size == 12 ? 0x41400000 : size == 20 ? 0x41a00000 : 0x42100000, style, 2, &font);
    GdipStringFormatGetGenericTypographic(&format);
    GdipGetImageGraphicsContext(image, &g);
    GdipGraphicsClear(g, 0xc00000ff);
    GdipCreateSolidFill(0x80ff8040, &brush);
    GdipSetTextRenderingHint(g, hint);
    GdipSetCompositingMode(g, 1);
    if (clip) GdipSetClipRectI(g, 3, 5, 20, 14, 0);
    status = GdipDrawString(g, word, -1, font, rect, format, brush);
    for (x = 0; x < 64 * 48; x++) { GdipBitmapGetPixel(image, x % 64, x / 64, &color); hash = (hash ^ color) * 16777619u; if (color != 0xc00000ff) count++; }
    number(" ", status); number(" ", count); number(" ", hash); end_line();
    GdipDeleteGraphics(g);
}

/* 線の種類を一度に全部通すと命令が多すぎるので、gdipmodey が残りを通す */
#ifndef FIRST
#define FIRST 0
#define LAST 1
#define NAME "gdipmodex"
#endif

static void texts(void) {
    static const U16 *const WORDS[3] = {u"Wy", u"a b", u"ab\ncd"};
    static const int SIZES[3] = {12, 20, 36};
    static const int STYLES[3] = {4, 8, 12};
    int s, h, w, k;
    for (s = 0; s < 3; s++)
    for (k = FIRST; k < LAST; k++)
    for (h = 1; h <= 4; h++)
    for (w = 0; w < 3; w++) {
        number("u ", (DWORD)s); number(" ", (DWORD)k); number(" ", (DWORD)h); number(" ", (DWORD)w);
        draw(u"MS Gothic", SIZES[s], STYLES[k], h, WORDS[w], 0, 0, 0);
        number("e ", (DWORD)s); number(" ", (DWORD)k); number(" ", (DWORD)h); number(" ", (DWORD)w);
        draw(u"MS Gothic", SIZES[s], STYLES[k], h, WORDS[w], 0x3f000000, 0x3fc00000, w == 1);
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say(NAME ": start"); end_line();
    token = gp_start();
    texts();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
