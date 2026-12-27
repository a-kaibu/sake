#include "gdiplus.h"
#include "gdipfam.h"
// 一色でない筆の文章の、下線と打ち消し線、輪郭の字、ClearType、光の強さで混ぜる合成、32 ビットでない絵。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateHatchBrush(int style, DWORD fore, DWORD back, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreateLineBrush(const REAL *from, const REAL *to, DWORD first, DWORD last, int wrap, GPOBJ *brush);
IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *brush);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int hint);
IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ g, int quality);
IMPORT DWORD WINAPI GdipSetCompositingMode(GPOBJ g, int mode);

static unsigned char area[24 * 48 * 4];
static unsigned char tile[4 * 4 * 4];

// 下線と打ち消し線、輪郭の字、ClearType、光の強さで混ぜる合成、32 ビットでない絵
static void more(GPOBJ picture, GPOBJ format) {
    static const DWORD KINDS_F[5] = {0x26200a, 0xe200b, 0x22009, 0x21005, 0x21808};
    static const REAL FROM[2] = {0, 0}, TO[2] = {0x41a00000, 0x41200000};
    static const struct { const U16 *face; REAL size; int style, hint, quality, mode; } LOOKS[7] = {
        {u"MS Gothic", 0x41900000, 12, 1, 0, 0}, {u"MS PGothic", 0x42000000, 0, 4, 0, 0}, {u"MS PGothic", 0x41800000, 0, 5, 0, 0},
        {u"MS Gothic", 0x41900000, 0, 4, 3, 0}, {u"MS PGothic", 0x41d00000, 4, 3, 0, 0},
        {u"MS Gothic", 0x42000000, 0, 1, 0, 0},
        {u"MS PGothic", 0x42000000, 0, 4, 0, 1},
    };
    int f, b, l, i;
    for (f = 0; f < 5; f++) for (b = 0; b < 4; b++) for (l = 0; l < 7; l++) {
        static const REAL AT[4] = {0x3f800000, 0x3f800000, 0, 0};
        GPOBJ image = 0, g = 0, brush = 0, family = 0, font = 0;
        // 16 ビットの色の絵への SourceCopy の、一色でない筆の文章は Windows と合っていない
        if (f == 3 && l == 6) continue;
        DWORD st, st2 = 0, st3 = 0, sum = 2166136261u;
        for (i = 0; i < 24 * 192; i++) area[i] = (unsigned char)(i * 37 + (i >> 5) * 11 + 3);
        st = GdipCreateBitmapFromScan0(48, 24, f == 3 ? 96 : f == 4 ? 144 : 192, KINDS_F[f], (PIXEL_BYTE *)area, &image);
        GdipGetImageGraphicsContext(image, &g);
        if (b == 0) st2 = GdipCreateHatchBrush(6, 0xff2040c0, 0xffe0a020, &brush);
        if (b == 1) st2 = GdipCreateLineBrush(FROM, TO, 0xff2040c0, 0xffe0a020, 0, &brush);
        if (b == 2) st2 = GdipCreateLineBrush(FROM, TO, 0x60ff0000, 0xc00000ff, 3, &brush);
        if (b == 3) st2 = GdipCreateTexture(picture, 0, &brush);
        GdipCreateFontFamilyFromName(LOOKS[l].face, 0, &family);
        GdipCreateFont(family, LOOKS[l].size, LOOKS[l].style, 2, &font);
        GdipSetTextRenderingHint(g, LOOKS[l].hint);
        GdipSetCompositingMode(g, LOOKS[l].mode);
        GdipSetCompositingQuality(g, f < 3 ? LOOKS[l].quality : 0);
        st3 = GdipDrawString(g, l == 5 ? u"AgAg" : u"Ag", -1, font, AT, format, brush);
        GdipDeleteGraphics(g);
        say("m "); say_hex(f << 8 | b << 4 | l); say(" "); say_status(st); say(" "); say_status(st2); say(" "); say_status(st3);
        for (i = 0; i < 24 * 192; i++) sum = (sum ^ area[i]) * 16777619u;
        say(" "); say_hex(sum); end_line();
    }
}

void entry(void) {
    DWORD token; int i;
    GPOBJ format = 0, picture = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    GdipStringFormatGetGenericTypographic(&format);
    for (i = 0; i < 64; i++) tile[i] = (unsigned char)(i * 53 + 7);
    GdipCreateBitmapFromScan0(4, 4, 16, 0x26200a, (PIXEL_BYTE *)tile, &picture);
    more(picture, format);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
