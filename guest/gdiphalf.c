/* GdipDrawString の、整数でない書体の大きさ。画素の数の丸めと、空白の後ろの字の画素より細かい位置。 */
#include "gdiplus.h"
#include "gdipshow.h"

/* ちょうど .5 の大きさ。 */
static void halves(const char *name, GPOBJ family, GPOBJ typographic, GPOBJ plain) {
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    int twice;
    int hint;
    view(176, 56);
    for (twice = 17; twice < 128; twice += twice < 63 ? 2 : 10) {
        if (twice == 63) {
            view(WIDTH, HEIGHT);
        }
        GPOBJ font = new_font(family, part(twice, 1));
        for (hint = 1; hint < HINTS; hint += 2) {
            one(name, (DWORD)twice, 0, u"Wab FF", font, AT, plain, hint);
            one(name, (DWORD)twice, 1, u"\u3042\u30a2\uff71 a\u6f22b", font, AT, plain, hint);
            one(name, (DWORD)twice, 2, u"iiii", font, AT, typographic, hint);
        }
        GdipDeleteFont(font);
    }
}

/* 1/16 画素ずつの大きさ。 */
static void sixteenths(GPOBJ family, GPOBJ plain) {
    static const U16 *const TEXT[] = {u"\u3042\u30a2\uff71\u6f22", u"\uff71\u6f22", u"\u3042\uff71\uff71\u6f22"};
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    int size;
    DWORD text;
    view(112, 48);
    for (size = 144; size < 384; size += 3) {
        GPOBJ font = new_font(family, part(size, 4));
        for (text = 0; text < 3; text++) {
            one("fine", (DWORD)size, text, TEXT[text], font, AT, plain, 1);
        }
        GdipDeleteFont(font);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    GPOBJ typographic = new_format(TRUE, NO_CLIP | NO_WRAP);
    GPOBJ plain = new_format(FALSE, 0);
    GPOBJ proportional = named(u"MS PGothic");
    halves("prop", proportional, typographic, plain);
    halves("mono", named(u"MS Gothic"), typographic, plain);
    sixteenths(proportional, plain);
    view(WIDTH, HEIGHT);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
