#include "gdiplus.h"
#include "gdipfam.h"
// 32 ビットでない色の並びの絵 (と SourceCopy の 32 ビットの絵) への文字。大きさ 32×16 の模様の絵に描き、画素の全体のハッシュを出す。
// 64 ビットの絵とパレットの絵は KINDS_F の番号を飛ばす。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *brush);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int hint);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int mode);
IMPORT DWORD WINAPI GdipFlush(GPOBJ g, int intention);

static unsigned char area[16 * 32 * 8];

void entry(void) {
    static const DWORD KINDS_F[11] = {0x26200a, 0x22009, 0xe200b, 0x21808, 0x21005, 0x21006, 0x61007, 0x34400d, 0x1c400e, 0x10300c, 0x30803};
    static const DWORD COLORS[3] = {0xff2040c0, 0x80e0a020, 0x00ffffff};
    DWORD token; int f, h, c, m, i;
    GPOBJ family = 0, font = 0, format = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    GdipCreateFontFamilyFromName(u"MS Gothic", 0, &family);
    GdipCreateFont(family, 0x41600000, 0, 2, &font);
    GdipStringFormatGetGenericTypographic(&format);
    for (f = 0; f < 11; f++) for (m = 0; m < 2; m++) for (h = 0; h < 6; h++) for (c = 0; c < 3; c++) {
        static const REAL AT[4] = {0, 0, 0, 0};
        GPOBJ image = 0, g = 0, brush = 0;
        DWORD st, st2 = 0, st3 = 0;
        if (f == 7 || f == 8 || f == 10) continue;
        int bits = KINDS_F[f] >> 8 & 0xff, stride = (32 * bits / 8 + 3) & ~3;
        DWORD sum = 2166136261u;
        for (i = 0; i < 16 * stride; i++) area[i] = (unsigned char)(i * 37 + (i >> 5) * 11 + 3);
        st = GdipCreateBitmapFromScan0(32, 16, stride, KINDS_F[f], (PIXEL_BYTE *)area, &image);
        st2 = GdipGetImageGraphicsContext(image, &g);
        if (g) {
            GdipCreateSolidFill(COLORS[c], &brush);
            GdipSetCompositingMode(g, m);
            GdipSetTextRenderingHint(g, h);
            st3 = GdipDrawString(g, u"Ag\x3042", -1, font, AT, format, brush);
            GdipDeleteGraphics(g);
        }
        say("f "); say_hex(f << 12 | m << 8 | h << 4 | c); say(" "); say_status(st); say(" "); say_status(st2); say(" "); say_status(st3);
        for (i = 0; i < 16 * stride; i++) sum = (sum ^ area[i]) * 16777619u;
        say(" "); say_hex(sum); end_line();
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
