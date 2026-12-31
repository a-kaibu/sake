#include "gdiplus.h"
#include "gdipfam.h"
#include "gdipbmp.h"
/* 比例する書体の仮名の、活字の並べ方の字の位置を測る。 */
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipMeasureString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, REAL *out_rect, int *fitted, int *lines);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *brush);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int hint);

static DWORD area[160 * 80];

static void one(DWORD index, const U16 *face, REAL size, const U16 *text, GPOBJ format, REAL width) {
    GPOBJ family = 0, font = 0, image = 0, g = 0, brush = 0;
    REAL at[4] = {0, 0, 0, 0};
    REAL box[4] = {0, 0, 0, 0};
    int fitted = 0, lines = 0, x, y;
    DWORD i, st, st2;
    at[2] = width;
    for (i = 0; i < 160 * 80; i++) area[i] = 0xffffffff;
    GdipCreateFontFamilyFromName(face, 0, &family);
    GdipCreateFont(family, size, 0, 2, &font);
    GdipCreateBitmapFromScan0(160, 80, 640, 0x26200a, (PIXEL_BYTE *)area, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipSetTextRenderingHint(g, 1);
    GdipCreateSolidFill(0xff000000, &brush);
    st = GdipMeasureString(g, text, -1, font, at, format, box, &fitted, &lines);
    st2 = GdipDrawString(g, text, -1, font, at, format, brush);
    say("c "); say_hex(index); say(" "); say_hex(st); say(" "); say_hex(st2);
    for (i = 0; i < 4; i++) { say(" "); say_hex(*(DWORD *)&box[i]); }
    say(" "); say_hex((DWORD)fitted); say(" "); say_hex((DWORD)lines);
    end_line();
    for (y = 0; y < 80; y++) {
        DWORD any = 0;
        for (x = 0; x < 160; x++) any |= (area[y * 160 + x] & 0xff) < 128;
        if (!any) continue;
        say(" r "); say_hex((DWORD)y);
        for (x = 0; x < 160; x += 32) {
            DWORD bits = 0, k;
            for (k = 0; k < 32; k++) bits |= (DWORD)((area[y * 160 + x + k] & 0xff) < 128) << k;
            say(" "); say_hex(bits);
        }
        end_line();
    }
    GdipDeleteGraphics(g);
    GdipDisposeImage(image);
}

void entry(void) {
    static const U16 *FACES[2] = {u"MS UI Gothic", u"MS PGothic"};
    static const U16 *TEXTS[3] = {u"\x3053\x3093\x306b\x3061\x306f", u"\xff8a\xff9d\xff76\xff78", u"\x30c6\x30ad\x30b9\x30c8\x3001\x3002"};
    static const DWORD SIZES[10] = {0x41400000, 0x41500000, 0x41600000, 0x41700000, 0x41800000, 0x41880000, 0x41900000, 0x41a00000, 0x4164cccd, 0x418ccccd};
    GPOBJ typographic = 0;
    DWORD token, b, t, n, index = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    GdipStringFormatGetGenericTypographic(&typographic);
    for (b = 0; b < 2; b++) for (n = 0; n < 10; n++) for (t = 0; t < 3; t++) {
        DWORD size = SIZES[n];
        one(index++, FACES[b], *(REAL *)&size, TEXTS[t], typographic, 0);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
