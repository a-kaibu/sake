/* GdipDrawString の描く画素を、文字の滑らかさ・大きさ・書体・位置・単位の組で測る。 */
#include "gdiplus.h"
#include "gdipshow.h"

IMPORT DWORD WINAPI GdipSetTextContrast(GPOBJ graphics, DWORD value);
IMPORT DWORD WINAPI GdipGetTextContrast(GPOBJ graphics, DWORD *value);

static GPOBJ typographic, plain;

/* 大きさと文章と滑らかさの組。 */
static void sizes(GPOBJ gothic, GPOBJ proportional) {
    /* 1/16 画素の大きさ。 */
    static const int SIZE[] = {9 * 16, 12 * 16, 13 * 16 + 5, 16 * 16, 20 * 16, 21 * 16, 22 * 16, 23 * 16, 24 * 16, 28 * 16 + 3, 32 * 16, 48 * 16, 64 * 16};
    static const U16 *const TEXT[] = {u"Ag(1j)", u"A b", u"\u3042\u30a2\uff71\u6f22", u"\u6f22a\u3001g"};
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    DWORD size;
    DWORD text;
    int hint;
    for (size = 0; size < sizeof SIZE / sizeof SIZE[0]; size++) {
        GPOBJ first = new_font(gothic, part(SIZE[size], 4));
        if (size == 0) {
            view(80, 32);
        } else if (size == 4) {
            view(112, 48);
        } else if (size == 9) {
            view(144, 56);
        } else if (size == 11) {
            view(WIDTH, HEIGHT);
        }
        GPOBJ second = new_font(proportional, part(SIZE[size], 4));
        for (text = 0; text < 4; text++) {
            for (hint = 1; hint < HINTS; hint++) {
                one("mono", size, text, TEXT[text], first, AT, plain, hint);
                one("prop", size, text, TEXT[text], second, AT, plain, hint);
                if (text > 1) {
                    one("tight", size, text, TEXT[text], first, AT, typographic, hint);
                }
            }
        }
        GdipDeleteFont(first);
        GdipDeleteFont(second);
    }
}

/* 始まりの端数。 */
static void places(GPOBJ gothic, GPOBJ proportional) {
    GPOBJ font = new_font(gothic, part(24, 0));
    GPOBJ wide = new_font(proportional, part(24, 0));
    int moved;
    int hint;
    view(64, 48);
    for (moved = 0; moved < 32; moved++) {
        REAL at[4];
        at[0] = part(320 + moved, 5);
        at[1] = part(320 + (moved * 11) % 32, 5);
        at[2] = 0;
        at[3] = 0;
        for (hint = 1; hint < HINTS; hint++) {
            one("at", (DWORD)moved, 0, u"Ag", font, at, plain, hint);
            one("at", (DWORD)moved, 1, u"\u6f22A", font, at, plain, hint);
        }
        one("fine", (DWORD)moved, 0, u"FG", wide, at, typographic, 3);
        one("fine", (DWORD)moved, 1, u"\u3042 g", wide, at, plain, 3);
    }
    GdipDeleteFont(font);
    GdipDeleteFont(wide);
}

/* 長さの単位と倍率。 */
static void units(GPOBJ gothic) {
    static const REAL AT[4] = {0x40a00000, 0x40a00000, 0, 0};
    static const REAL SCALE[] = {ONE, 0x3f400000, 0x40000000};
    GPOBJ font = NULL;
    int unit;
    DWORD scale;
    int hint;
    for (unit = 0; unit < 7; unit++) {
        if (unit == 1) {
            continue;
        }
        GdipCreateFont(gothic, unit == 4 ? part(1, 2) : part(unit == 5 ? 80 : 14, 0), 0, unit, &font);
        for (scale = 0; scale < 3; scale++) {
            canvas(ARGB, WHITE);
            GdipSetPageScale(graphics, SCALE[scale]);
            for (hint = 1; hint < HINTS; hint += 3) {
                GdipSetPageUnit(graphics, PIXELS);
                one("unit", (DWORD)unit, scale, u"Ag\u6f22", font, AT, plain, hint);
                GdipSetPageUnit(graphics, 3);
                one("point", (DWORD)unit, scale, u"Ag\u6f22", font, AT, plain, hint);
            }
        }
        GdipSetPageScale(graphics, ONE);
        GdipSetPageUnit(graphics, PIXELS);
        GdipDeleteFont(font);
    }
}

/* 引数の誤り。 */
static void refusals(GPOBJ gothic) {
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    GPOBJ font = new_font(gothic, part(16, 0));
    DWORD held = 0;
    canvas(ARGB, WHITE);
    GdipSetTextRenderingHint(graphics, 1);
    say("graphics");
    tell(GdipDrawString(NULL, u"a", -1, font, AT, NULL, black), WHITE);
    say("text");
    tell(GdipDrawString(graphics, NULL, -1, font, AT, NULL, black), WHITE);
    say("font");
    tell(GdipDrawString(graphics, u"a", -1, NULL, AT, NULL, black), WHITE);
    say("rect");
    tell(GdipDrawString(graphics, u"a", -1, font, NULL, NULL, black), WHITE);
    say("brush");
    tell(GdipDrawString(graphics, u"a", -1, font, AT, NULL, NULL), WHITE);
    say("nobrush");
    tell(GdipDrawString(graphics, u"", -1, font, AT, NULL, NULL), WHITE);
    say("empty");
    tell(GdipDrawString(graphics, u"", -1, font, AT, NULL, black), WHITE);
    say("none");
    tell(GdipDrawString(graphics, u"abc", 0, font, AT, NULL, black), WHITE);
    say("negative");
    tell(GdipDrawString(graphics, u"abc", -2, font, AT, NULL, black), WHITE);
    say("two");
    tell(GdipDrawString(graphics, u"abc", 2, font, AT, NULL, black), WHITE);
    refused("set", GdipSetTextContrast(NULL, 4));
    refused("get", GdipGetTextContrast(NULL, &held));
    refused("out", GdipGetTextContrast(graphics, NULL));
    GdipDeleteFont(font);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    GPOBJ gothic = named(u"MS Gothic");
    GPOBJ proportional;
    typographic = new_format(TRUE, NO_CLIP | NO_WRAP);
    plain = new_format(FALSE, 0);
    proportional = named(u"MS PGothic");
    sizes(gothic, proportional);
    places(gothic, proportional);
    view(160, HEIGHT);
    units(gothic);
    view(64, 48);
    refusals(gothic);
    view(WIDTH, HEIGHT);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
