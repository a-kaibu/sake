/* GdipDrawString の、下線と打ち消し線。太さと高さ、行の中の範囲、字との重なり方を測る。 */
#include "gdiplus.h"
#include "gdipshow.h"

IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ graphics, int mode);

#define UNDERLINED 4
#define STRUCK 8

static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
static GPOBJ gothic, proportional, plain, typographic;

/* 1/16 画素の大きさ `size` の、書式 `style` のフォントで一つ描く。 */
static void lined(const char *name, GPOBJ family, int size, int style, const U16 *text, const REAL *rect, GPOBJ format, int hint) {
    GPOBJ font = NULL;
    GdipCreateFont(family, part(size, 4), style, PIXELS, &font);
    one(name, (DWORD)size, (DWORD)style, text, font, rect, format, hint);
    GdipDeleteFont(font);
}

/* 太さと高さ。 */
static void sizes(void) {
    int size;
    view(128, HEIGHT);
    for (size = 9 * 16; size <= 64 * 16; size += 23) {
        lined("size", gothic, size, UNDERLINED | STRUCK, u"\u00a0a\u00a0", AT, typographic, 1);
        lined("size", gothic, size, UNDERLINED | STRUCK, u"\u00a0a\u00a0", AT, typographic, 4);
        lined("size", proportional, size, UNDERLINED | STRUCK, u"\u3042b", AT, plain, 4);
    }
}

/* 始まりの端数。 */
static void places(void) {
    int moved;
    int hint;
    view(80, 48);
    for (moved = 0; moved < 16; moved++) {
        REAL at[4] = {0, 0, 0, 0};
        at[0] = part(160 + moved, 4);
        at[1] = part(160 + moved * 7 % 16, 4);
        for (hint = 1; hint < HINTS; hint++) {
            lined("at", gothic, 24 * 16, UNDERLINED, u"ab", at, plain, hint);
            lined("at", proportional, 24 * 16, STRUCK, u"\u3042b", at, plain, hint);
        }
    }
}

/* 行の中の範囲。 */
static void ranges(void) {
    static const U16 *const TEXT[] = {u"  a  ", u"   ", u"a \u3042 b", u"a\tb", u"\ta", u"a\n\nb ", u"aaa bbb ccc", u"\u3042\u3044 \u3046"};
    static const DWORD FLAGS[] = {0, 0x800, NO_WRAP, NO_CLIP};
    static const REAL BOX[4] = {0x41240000, 0x41240000, 0x42880000, 0x42700000};
    DWORD text;
    DWORD flags;
    DWORD align;
    int hint;
    view(112, HEIGHT);
    for (flags = 0; flags < 4; flags++) {
        for (align = 0; align < 3; align++) {
            GPOBJ format = new_format(FALSE, FLAGS[flags]);
            GdipSetStringFormatAlign(format, align);
            for (text = 0; text < 8; text++) {
                for (hint = 1; hint < HINTS; hint += 3) {
                    say_dec(flags);
                    say_dec(align);
                    lined(" range", proportional, 20 * 16 + (int)text, UNDERLINED, TEXT[text], BOX, format, hint);
                }
            }
            GdipDeleteStringFormat(format);
        }
    }
}

/* 透ける筆と、縁の滑らかさと、長さの単位と倍率。 */
static void settings(void) {
    static const REAL SMALL[4] = {0x40a00000, 0x40a00000, 0, 0};
    GPOBJ whole = black;
    int hint;
    int mode;
    view(112, HEIGHT);
    GdipCreateSolidFill(0x80402010, &black);
    for (hint = 1; hint < HINTS; hint++) {
        lined("ink", gothic, 40 * 16, UNDERLINED | STRUCK, u"\u6f22g", AT, plain, hint);
        lined("ink", proportional, 40 * 16, UNDERLINED | STRUCK, u"g \u3042", AT, plain, hint);
    }
    GdipDeleteBrush(black);
    black = whole;
    for (mode = 0; mode < 5; mode++) {
        GdipSetSmoothingMode(graphics, mode);
        for (hint = 1; hint < HINTS; hint += 3) {
            lined("smooth", gothic, 24 * 16 + mode, UNDERLINED, u"ab", AT, plain, hint);
        }
    }
    GdipSetSmoothingMode(graphics, 0);
    for (mode = 2; mode < 8; mode++) {
        GdipSetPageScale(graphics, part(mode * 3, 3));
        for (hint = 1; hint < HINTS; hint += 3) {
            GdipSetPageUnit(graphics, PIXELS);
            lined("scale", gothic, 14 * 16 + mode, UNDERLINED | STRUCK, u"ab", SMALL, plain, hint);
            GdipSetPageUnit(graphics, 3);
            lined("point", gothic, 14 * 16 + mode, UNDERLINED | STRUCK, u"a\u3042", SMALL, plain, hint);
        }
    }
    GdipSetPageScale(graphics, ONE);
    GdipSetPageUnit(graphics, PIXELS);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    gothic = named(u"MS Gothic");
    proportional = named(u"MS PGothic");
    plain = new_format(FALSE, 0);
    typographic = new_format(TRUE, NO_CLIP | NO_WRAP);
    sizes();
    places();
    ranges();
    settings();
    view(WIDTH, HEIGHT);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
