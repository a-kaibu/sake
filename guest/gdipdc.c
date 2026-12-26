/*
 * 32 ビットの DIB を選んだメモリ DC への GDI+ の塗り・線・文字の画素を、上から下と下から上の DIB、下地、色、
 * 文字の滑らかさの組で出す。
 */
#include "gdiplus.h"
#include "gdipfam.h"
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipCreateFromHDC(void *dc, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ g, GPOBJ brush, int x, int y, int w, int h);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ g, GPOBJ pen, int x0, int y0, int x1, int y1);
IMPORT void *WINAPI CreateCompatibleDC(void *dc);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, void *section, DWORD offset);
IMPORT void *WINAPI SelectObject(void *dc, void *object);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int hint);
static DWORD paint(GPOBJ g, int k, GPOBJ brush, GPOBJ pen, GPOBJ font, GPOBJ format) {
    static const REAL AT[4] = {0, 0, 0, 0};
    if (k == 0) return GdipFillRectangleI(g, brush, 3, 3, 20, 10);
    if (k == 1) return GdipDrawLineI(g, pen, 1, 2, 28, 17);
    GdipSetTextRenderingHint(g, k - 2);
    return GdipDrawString(g, u"Ag", -1, font, AT, format, brush);
}
void entry(void) {
    static const DWORD BACKS[4] = {0, 0x00336699, 0xff336699, 0x80336699};
    static const DWORD COLORS[4] = {0xffff0000, 0x80ff0000, 0x01ff0000, 0x00ff0000};
    DWORD token; int b, c, i, k, up;
    GPOBJ family = 0, font = 0, format = 0;
    void *dc, *bits, *bitmap;
    DWORD info[11];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (i = 0; i < 11; i++) info[i] = 0;
    info[0] = 40; info[1] = 32; info[2] = (DWORD)-32; info[3] = 1 | 32 << 16;
    dc = CreateCompatibleDC(0);
    GdipCreateFontFamilyFromName(u"MS Gothic", 0, &family);
    GdipCreateFont(family, 0x41600000, 0, 2, &font);
    GdipStringFormatGetGenericTypographic(&format);
    /* 初めの文章が最後のエラーを 0 にする違いは DC と関係が無いので、下地の外で先に一度置く */
    {
        static const REAL AT[4] = {0, 0, 0, 0};
        GPOBJ image = 0, g = 0, brush = 0;
        static DWORD spare[32 * 32];
        GdipCreateBitmapFromScan0(32, 32, 128, 0x22009, (PIXEL_BYTE *)spare, &image);
        GdipGetImageGraphicsContext(image, &g);
        GdipCreateSolidFill(0xff000000, &brush);
        GdipDrawString(g, u"Ag", -1, font, AT, format, brush);
    }
    SetLastError(MARK);
    for (up = 0; up < 2; up++) {
    info[2] = up ? 32 : (DWORD)-32;
    bitmap = CreateDIBSection(0, info, 0, &bits, 0, 0);
    SelectObject(dc, bitmap);
    for (b = 0; b < 4; b++) for (c = 0; c < 4; c++) for (k = 0; k < 8; k++) {
        GPOBJ g = 0, brush = 0, pen = 0;
        DWORD st = 0, st2 = 0;
        DWORD *px = (DWORD *)bits;
        for (i = 0; i < 1024; i++) { px[up ? (31 - i / 32) * 32 + i % 32 : i] = BACKS[b] + (i % 7) * 0x010203; }
        GdipCreateSolidFill(COLORS[c], &brush);
        GdipCreatePen1(COLORS[c], 0x3f800000, 0, &pen);
        st = GdipCreateFromHDC(dc, &g);
        st2 = paint(g, k, brush, pen, font, format);
        GdipDeleteGraphics(g);
        {
            DWORD sum = 2166136261u;
            for (i = 0; i < 1024; i++) sum = (sum ^ px[up ? (31 - i / 32) * 32 + i % 32 : i]) * 16777619u;
            say("r "); say_hex(up << 12 | b << 8 | c << 4 | k); say(" "); say_status(st); say(" "); say_status(st2); say(" "); say_hex(sum); end_line();
        }
    }
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
