/* 合成モード (GdipSetCompositingMode) と GdipGraphicsClear を、色の並び・塗り方・状態の保存・DC の描く先で測る。 */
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

static const DWORD KINDS[8] = {ARGB, PARGB, RGB32, 0x00021808, 0x00021006, 0x00021005, 0x00061007, 0x00030803};

static void number(const char *name, DWORD value) { say(name); say_hex(value); }

/* 絵の (x, y) の画素の、その並びのままのバイト (始めの 4 バイトまで)。 */
static DWORD raw(GPOBJ image, DWORD format, int x, int y) {
    BITMAPDATA data;
    int rect[4] = {0, 0, 8, 8};
    DWORD value = 0;
    int bytes = (int)((format >> 8) & 0xff) / 8, i;
    if (GdipBitmapLockBits(image, rect, 1, format, &data)) return 0xdddddddd;
    for (i = 0; i < bytes && i < 4; i++) value |= (DWORD)data.scan0[y * data.stride + x * bytes + i] << (8 * i);
    GdipBitmapUnlockBits(image, &data);
    return value;
}

static void formats(void) {
    static const DWORD CLEARS[5] = {0xff336699, 0x80336699, 0x00336699, 0x01ff0000, 0xfffefdfc};
    static const DWORD FILLS[4] = {0x80ff8040, 0x00ff8040, 0xff123456, 0x01ffffff};
    int k, i, mode;
    for (k = 0; k < 8; k++) {
        GPOBJ image = new_bitmap(8, 8, KINDS[k]), g = 0;
        DWORD made = GdipGetImageGraphicsContext(image, &g);
        number("f ", (DWORD)k); number(" made=", made); end_line();
        if (made) continue;
        for (i = 0; i < 5; i++) {
            DWORD status = GdipGraphicsClear(g, CLEARS[i]);
            number("c ", (DWORD)k); number(" ", (DWORD)i); number(" ", status); number(" ", raw(image, KINDS[k], 3, 3)); end_line();
        }
        for (mode = 0; mode < 2; mode++)
        for (i = 0; i < 4; i++) {
            GPOBJ brush = 0;
            DWORD status, set;
            GdipSetCompositingMode(g, 0);
            GdipGraphicsClear(g, 0xc00000ff);
            GdipCreateSolidFill(FILLS[i], &brush);
            set = GdipSetCompositingMode(g, mode);
            status = GdipFillRectangleI(g, brush, 1, 1, 4, 4);
            number("s ", (DWORD)k); number(" ", (DWORD)mode); number(" ", (DWORD)i); number(" ", set); number(" ", status);
            number(" ", raw(image, KINDS[k], 3, 3)); number(" ", raw(image, KINDS[k], 6, 6)); end_line();
        }
        GdipDeleteGraphics(g);
    }
}

static void shapes(void) {
    static const REAL AT[4] = {0, 0, 0, 0};
    static const int FROM[2] = {0, 0}, TO[2] = {8, 0};
    static DWORD cells[4] = {0x80ff0000, 0x0000ff00, 0xff0000ff, 0x40808080};
    GPOBJ family = 0, font = 0, format = 0;
    int k, mode, hint, x;
    GdipCreateFontFamilyFromName(u"MS Gothic", 0, &family);
    GdipCreateFont(family, 0x41400000, 0, 2, &font);
    GdipStringFormatGetGenericTypographic(&format);
    for (mode = 0; mode < 2; mode++)
    for (k = 0; k < 8; k++) {
        GPOBJ image = new_bitmap(8, 8, ARGB), g = 0, brush = 0, pen = 0, other = 0, tile = 0;
        DWORD status = 0;
        GdipGetImageGraphicsContext(image, &g);
        GdipGraphicsClear(g, 0xc00000ff);
        GdipSetCompositingMode(g, mode);
        GdipCreateSolidFill(0x80ff8040, &brush);
        GdipCreatePen1(0x80ff8040, ONE, 0, &pen);
        if (k == 0) { GdipSetSmoothingMode(g, 4); status = GdipFillRectangle(g, brush, 0x3fc00000, 0x3fc00000, 0x40600000, 0x40600000); }
        if (k == 1) { status = GdipDrawLineI(g, pen, 0, 0, 7, 3); }
        if (k == 2) { GdipSetSmoothingMode(g, 4); status = GdipDrawLineI(g, pen, 0, 0, 7, 3); }
        if (k == 3) { GdipCreateLineBrushI(FROM, TO, 0x40ff0000, 0xc000ff00, 0, &other); status = GdipFillRectangleI(g, other, 1, 1, 6, 6); }
        if (k == 4) { GdipCreateBitmapFromScan0(2, 2, 8, ARGB, (PIXEL_BYTE *)cells, &tile); GdipCreateTexture(tile, 0, &other); status = GdipFillRectangleI(g, other, 1, 1, 6, 6); }
        if (k == 5) { GdipCreateHatchBrush(2, 0x80ff0000, 0x2000ff00, &other); status = GdipFillRectangleI(g, other, 0, 0, 8, 8); }
        if (k == 6) { GdipSetClipRectI(g, 2, 2, 3, 3, 0); status = GdipGraphicsClear(g, 0x80102030); }
        if (k == 7) { GdipTranslateWorldTransform(g, 0x40000000, 0x40000000, 0); GdipSetSmoothingMode(g, 4); status = GdipGraphicsClear(g, 0x80102030); }
        number("p ", (DWORD)mode); number(" ", (DWORD)k); number(" ", status);
        for (x = 0; x < 64; x++) { if (x % 8 == 0) { end_line(); say(" "); } number(" ", raw(image, ARGB, x % 8, x / 8)); }
        end_line();
        GdipDeleteGraphics(g);
    }
    for (mode = 0; mode < 2; mode++)
    for (hint = 0; hint <= 5; hint++) {
        /* SourceCopy の下で Ok になる 1 から 4 は、Windows が文字の画素の一部だけを書くので、ここでは比べない (#1469) */
        if (mode == 1 && hint != 0 && hint != 5) continue;
        GPOBJ image = new_bitmap(16, 16, ARGB), g = 0, brush = 0;
        DWORD set, status, first, hash = 2166136261u, color = 0;
        GdipGetImageGraphicsContext(image, &g);
        GdipGraphicsClear(g, 0xffffffff);
        GdipCreateSolidFill(0x80000000, &brush);
        first = GdipSetTextRenderingHint(g, hint);
        set = GdipSetCompositingMode(g, mode);
        status = GdipDrawString(g, u"Ag", -1, font, AT, format, brush);
        for (x = 0; x < 256; x++) { GdipBitmapGetPixel(image, x % 16, x / 16, &color); hash = (hash ^ color) * 16777619u; }
        number("t ", (DWORD)mode); number(" ", (DWORD)hint); number(" ", first); number(" ", set); number(" ", status);
        number(" ", GdipSetTextRenderingHint(g, hint)); number(" ", hash); end_line();
        GdipDeleteGraphics(g);
    }
}

static void states(void) {
    static const int VALUES[5] = {0, 1, 2, -1, 0x7fffffff};
    GPOBJ image = new_bitmap(8, 8, ARGB), g = 0;
    int i, got;
    DWORD a, b;
    GdipGetImageGraphicsContext(image, &g);
    got = 99; a = GdipGetCompositingMode(g, &got); number("d ", a); number(" ", (DWORD)got); end_line();
    for (i = 0; i < 5; i++) {
        DWORD state = 0;
        a = GdipSetCompositingMode(g, VALUES[i]); got = 99; b = GdipGetCompositingMode(g, &got);
        number("v ", a); number(" ", b); number(" ", (DWORD)got);
        GdipSaveGraphics(g, &state); got = 99; GdipGetCompositingMode(g, &got); number(" save=", (DWORD)got);
        GdipSetCompositingMode(g, 0); GdipRestoreGraphics(g, state); got = 99; GdipGetCompositingMode(g, &got); number(" back=", (DWORD)got);
        GdipBeginContainer2(g, &state); got = 99; GdipGetCompositingMode(g, &got); number(" in=", (DWORD)got);
        GdipSetCompositingMode(g, 1); GdipEndContainer(g, state); got = 99; GdipGetCompositingMode(g, &got); number(" out=", (DWORD)got);
        end_line();
    }
    number("n ", GdipSetCompositingMode(0, 1)); number(" ", GdipGetCompositingMode(0, &got)); number(" ", GdipGetCompositingMode(g, 0));
    number(" ", GdipGraphicsClear(0, 0)); end_line();
    GdipSetCompositingMode(g, 1);
    number("q ", GdipSetCompositingQuality(g, 2)); number(" ", GdipGetCompositingMode(g, &got)); number(" ", (DWORD)got); end_line();
}

static void dcs(void) {
    static const DWORD COLORS[4] = {0xff336699, 0x80336699, 0x00336699, 0xfffefdfc};
    DWORD info[11];
    void *bits, *dc, *bitmap;
    int i;
    for (i = 0; i < 11; i++) info[i] = 0;
    info[0] = 40; info[1] = 8; info[2] = (DWORD)-8; info[3] = 1 | 32 << 16;
    dc = CreateCompatibleDC(0);
    bitmap = CreateDIBSection(0, info, 0, &bits, 0, 0);
    SelectObject(dc, bitmap);
    for (i = 0; i < 4; i++) {
        GPOBJ g = 0, brush = 0;
        DWORD *px = (DWORD *)bits, status, made;
        int k;
        for (k = 0; k < 64; k++) px[k] = 0x40102030;
        made = GdipCreateFromHDC(dc, &g);
        status = GdipGraphicsClear(g, COLORS[i]);
        number("h ", made); number(" ", status); number(" ", px[9]);
        GdipSetCompositingMode(g, 1);
        GdipCreateSolidFill(COLORS[i], &brush);
        status = GdipFillRectangleI(g, brush, 0, 0, 4, 4);
        number(" ", status); number(" ", px[9]); end_line();
        GdipDeleteGraphics(g);
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipmodeb: start"); end_line();
    token = gp_start();
    formats();
    shapes();
    states();
    dcs();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
