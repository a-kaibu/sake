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
static DWORD pixels[100 * 48];

static void draw(DWORD size, const U16 *word, int wide, int mode) {
    GPOBJ family = 0, font = 0, format = 0, image = new_bitmap(wide, 48, ARGB), g = 0, brush = 0;
    REAL rect[4] = {0, 0, 0, 0};
    DWORD status, color = 0;
    int x;
    GdipCreateFontFamilyFromName(u"MS Gothic", 0, &family);
    GdipCreateFont(family, size, 0, 2, &font);
    GdipStringFormatGetGenericTypographic(&format);
    GdipGetImageGraphicsContext(image, &g);
    GdipGraphicsClear(g, 0xc00000ff);
    GdipCreateSolidFill(0x80ff8040, &brush);
    GdipSetTextRenderingHint(g, 1);
    GdipSetCompositingMode(g, mode);
    status = GdipDrawString(g, word, -1, font, rect, format, brush);
    number("t ", size); number(" ", (DWORD)wide); number(" ", (DWORD)mode); number(" ", status); end_line();
    read_pixels(image, wide, 48, pixels);
    for (x = 0; x < wide * 48; x++) {
        color = pixels[x];
        say(color == 0xc00000ff ? "." : "#");
        if (x % wide == wide - 1) end_line();
    }
    GdipDeleteGraphics(g);
}

static void texts(void) {
    /* 10, 12, 14, 16, 18, 20, 24, 32, 40 px */
    static const DWORD SIZES[9] = {0x41200000, 0x41400000, 0x41600000, 0x41800000, 0x41900000, 0x41a00000, 0x41c00000, 0x42000000, 0x42200000};
    int s, mode;
    for (s = 0; s < 9; s++)
    for (mode = 1; mode >= 0; mode--) {
        draw(SIZES[s], u"/", 64, mode);
        draw(SIZES[s], u"\x25a0", 64, mode);
        draw(SIZES[s], u"/", 100, mode);
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipmodew: start"); end_line();
    token = gp_start();
    texts();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
