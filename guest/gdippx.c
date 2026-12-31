/* 変換の下の一色でない筆の文章を測る。正解は Windows の出力 (guest/gdippx.golden)。 */
#include "gdiplus.h"
#include "gdipfam.h"
// 一色でない筆の文章。48×24 の模様の絵に描き、画素の全体のハッシュを出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateHatchBrush(int style, DWORD fore, DWORD back, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreateLineBrush(const REAL *from, const REAL *to, DWORD first, DWORD last, int wrap, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *brush);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int hint);

IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ g, REAL x, REAL y, int order);
static unsigned char area[24 * 48 * 4];
static unsigned char tile[4 * 4 * 4];

void entry(void) {
    static const REAL FROM[2] = {0, 0}, TO[2] = {0x41a00000, 0x41200000};
    static const DWORD HINTS[4] = {1, 3, 4, 5};
    DWORD token; int b, h, w, i;
    GPOBJ family = 0, font = 0, format = 0, picture = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    GdipCreateFontFamilyFromName(u"MS Gothic", 0, &family);
    GdipCreateFont(family, 0x41200000, 0, 2, &font);
    GdipStringFormatGetGenericTypographic(&format);
    for (i = 0; i < 64; i++) tile[i] = (unsigned char)(i * 53 + 7);
    GdipCreateBitmapFromScan0(4, 4, 16, 0x26200a, (PIXEL_BYTE *)tile, &picture);
    for (b = 0; b < 4; b++) for (h = 0; h < 4; h++) for (w = 0; w < 4; w++) {
        static const REAL AT[4] = {0x3f800000, 0x3f800000, 0, 0};
        GPOBJ image = 0, g = 0, brush = 0;
        DWORD st, sum = 2166136261u;
        for (i = 0; i < 24 * 192; i++) area[i] = (unsigned char)(i * 37 + (i >> 5) * 11 + 3);
        GdipCreateBitmapFromScan0(48, 24, 192, 0x26200a, (PIXEL_BYTE *)area, &image);
        GdipGetImageGraphicsContext(image, &g);
        if (b == 0) GdipCreateHatchBrush(6, 0xff2040c0, 0xffe0a020, &brush);
        if (b == 1) GdipCreateLineBrush(FROM, TO, 0xff2040c0, 0xffe0a020, 0, &brush);
        if (b == 2) GdipCreateLineBrush(FROM, TO, 0x60ff0000, 0xc00000ff, 3, &brush);
        if (b == 3) GdipCreateTexture(picture, 0, &brush);
        if (w == 0) GdipTranslateWorldTransform(g, 0x40400000, 0x40000000, 0);
        if (w == 1) GdipScaleWorldTransform(g, 0x40000000, 0x40000000, 0);
        if (w == 2) { GdipScaleWorldTransform(g, 0x3fc00000, 0x3fc00000, 0); GdipTranslateWorldTransform(g, 0x40000000, 0x40000000, 0); }
        if (w == 3) GdipTranslateWorldTransform(g, 0x41200000, 0x40800000, 0);
        GdipSetTextRenderingHint(g, (int)HINTS[h]);
        st = GdipDrawString(g, u"Ag\x3042", -1, font, AT, format, brush);
        GdipDeleteGraphics(g);
        say("f "); say_hex((DWORD)(b << 8 | h << 4 | w)); say(" "); say_hex(st);
        for (i = 0; i < 24 * 192; i++) sum = (sum ^ area[i]) * 16777619u;
        say(" "); say_hex(sum); end_line();
        GdipDeleteBrush(brush);
        GdipDisposeImage(image);
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
