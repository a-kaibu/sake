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

static DWORD pixels[24 * 20];

static void texts(void) {
    static const REAL RECTS[2][4] = {{0, 0, 0, 0}, {0x40000000, 0x40400000, 0, 0}};
    static const U16 *const WORDS[4] = {u"Ag", u"l", u"A A", u"jf"};
    static const int HINTS[3] = {1, 2, 4};
    GPOBJ family = 0, font = 0, format = 0;
    int h, w, x, mode;
    GdipCreateFontFamilyFromName(u"MS Gothic", 0, &family);
    GdipCreateFont(family, 0x41400000, 0, 2, &font);
    GdipStringFormatGetGenericTypographic(&format);
    for (h = 0; h < 3; h++)
    for (w = 0; w < 4; w++)
    for (mode = 1; mode >= 0; mode--) {
        GPOBJ image = new_bitmap(24, 20, ARGB), g = 0, brush = 0;
        DWORD status;
        if (mode == 0 && w) continue;
        GdipGetImageGraphicsContext(image, &g);
        GdipGraphicsClear(g, 0xc00000ff);
        GdipCreateSolidFill(0x80ff8040, &brush);
        GdipSetTextRenderingHint(g, HINTS[h]);
        GdipSetCompositingMode(g, mode);
        status = GdipDrawString(g, WORDS[w], -1, font, RECTS[w & 1], format, brush);
        number("t ", (DWORD)HINTS[h]); number(" ", (DWORD)w); number(" ", (DWORD)mode); number(" ", status); end_line();
        read_pixels(image, 24, 20, pixels);
        for (x = 0; x < 24 * 20; x++) { number(" ", pixels[x]); if (x % 24 == 23) end_line(); }
        GdipDeleteGraphics(g);
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipmodet: start"); end_line();
    token = gp_start();
    texts();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
