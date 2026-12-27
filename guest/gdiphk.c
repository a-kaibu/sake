#include "gdiplus.h"
#include "gdipfam.h"
// アクセス キーの下線 (HotkeyPrefixShow) を引く文章。画素の全体のハッシュを出す。
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateFont(GPOBJ family, REAL size, int style, int unit, GPOBJ *font);
IMPORT DWORD WINAPI GdipStringFormatGetGenericTypographic(GPOBJ *format);
IMPORT DWORD WINAPI GdipCreateStringFormat(int flags, int language, GPOBJ *format);
IMPORT DWORD WINAPI GdipCloneStringFormat(GPOBJ format, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetStringFormatHotkeyPrefix(GPOBJ format, int value);
IMPORT DWORD WINAPI GdipSetStringFormatAlign(GPOBJ format, int value);
IMPORT DWORD WINAPI GdipDrawString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, GPOBJ brush);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ g);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *brush);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ g, int hint);

#define W 192
#define H 96
static DWORD area[W * H], plain[W * H];

static void paint(DWORD *to, GPOBJ font, GPOBJ format, int hint, const U16 *text) {
    static const REAL AT[4] = {0x40000000, 0x40000000, 0x43340000, 0x42b40000};
    GPOBJ image = 0, g = 0, brush = 0;
    int i;
    for (i = 0; i < W * H; i++) to[i] = 0xffffffff;
    GdipCreateBitmapFromScan0(W, H, W * 4, 0x26200a, (PIXEL_BYTE *)to, &image);
    GdipGetImageGraphicsContext(image, &g);
    GdipCreateSolidFill(0xff000000, &brush);
    GdipSetTextRenderingHint(g, hint);
    say_status(GdipDrawString(g, text, -1, font, AT, format, brush));
    GdipDeleteGraphics(g);
}

void entry(void) {
    static const U16 *const NAMES[1] = {u"MS Gothic"};
    static const REAL SIZES[6] = {0x41300000, 0x41400000, 0x41600000, 0x41800000, 0x41c00000, 0x42100000};
    static const int HINTS[5] = {0, 1, 3, 4, 5};
    static const U16 *const WITH[5] = {u"&File gq", u"Sa&ve as", u"Ai&gl &q", u"A&&B &C", u"Ex&it\nO&pen"};
    static const U16 *const WITHOUT[5] = {u"File gq", u"Save as", u"Aigl q", u"A&B C", u"Exit\nOpen"};
    DWORD token; int f, s, h, t, typo, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    for (f = 0; f < 1; f++) for (s = 0; s < 3; s++) for (typo = 0; typo < 2; typo++) for (h = 0; h < 5; h++) for (t = 0; t < 5; t++) {
        GPOBJ family = 0, font = 0, base = 0, shows = 0, none = 0;
        DWORD sum = 2166136261u;
        if (t == 2 || t == 3 || (t == 4 && !(h == 1 && typo == 0))) continue;
        if (h != 1 && !(s == 2 || s == 4)) continue;
        GdipCreateFontFamilyFromName(NAMES[f], 0, &family);
        GdipCreateFont(family, SIZES[s], 0, 2, &font);
        if (typo) GdipStringFormatGetGenericTypographic(&base); else GdipCreateStringFormat(0, 0, &base);
        GdipCloneStringFormat(base, &shows);
        GdipCloneStringFormat(base, &none);
        GdipSetStringFormatHotkeyPrefix(shows, 1);
        if (t == 2) { GdipSetStringFormatAlign(shows, 2); GdipSetStringFormatAlign(none, 2); }
        say("c "); say_hex(f << 16 | s << 12 | typo << 8 | h << 4 | t); say(" ");
        paint(area, font, shows, HINTS[h], WITH[t]); say(" ");
        paint(plain, font, none, HINTS[h], WITHOUT[t]); say(" ");
        for (i = 0; i < W * H; i++) sum = (sum ^ area[i]) * 16777619u;
        say_hex(sum); end_line();
    }
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
