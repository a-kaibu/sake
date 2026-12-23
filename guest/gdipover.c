/*
 * GdipDrawString の、重なる字の濃さと、透けた絵で触る範囲と、長方形の端の画素。
 *
 * 透けた絵 (ARGB) では、読んで書き戻すだけで色の値が変わるので、触った画素が背景と違う。
 */
#include "gdiplus.h"
#include "gdipshow.h"
#include "drawfont.h"

#define OVERLAPS 22

static unsigned char files[OVERLAPS][sizeof DRAWFONT];

/* 線の並ぶ字の送り幅を `advance` にし、`fixed` なら等幅にした、`index` 番目の書体。 */
static GPOBJ narrowed(int index, int advance, BOOL fixed) {
    unsigned char *file = files[index];
    unsigned char *at;
    DWORD i;
    for (i = 0; i < sizeof DRAWFONT; i++) {
        file[i] = DRAWFONT[i];
    }
    if (fixed) {
        table(file, "post")[15] = 1;
    }
    at = table(file, "hmtx");
    for (i = 0; i < 9; i++) {
        if (at[4 * i] == 8 && at[4 * i + 1] == 0) {
            put_short(at + 4 * i, advance);
        }
    }
    return family_of(file, sizeof DRAWFONT);
}

/* 重なる字。 */
static void overlaps(GPOBJ typographic) {
    static const U16 *const TEXT[] = {u"FF", u"GG", u"FG", u"GF"};
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    int index;
    DWORD text;
    view(128, 80);
    for (index = 0; index < OVERLAPS; index++) {
        BOOL fixed = index >= 7;
        GPOBJ font = new_font(narrowed(index, fixed ? 26 + (index - 7) * 84 : 32 + index * 32, fixed), part(64, 0));
        for (text = 0; text < 4; text++) {
            if (!fixed) {
                one("over", (DWORD)index, text, TEXT[text], font, AT, typographic, 1);
                one("over", (DWORD)index, text, TEXT[text], font, AT, typographic, 3);
            }
            one("over", (DWORD)index, text, TEXT[text], font, AT, typographic, 5);
        }
        GdipDeleteFont(font);
    }
}

/* 透けた絵に描いた物。 */
static void touched(DWORD name, DWORD back, const U16 *text, GPOBJ font, GPOBJ format, GPOBJ brush) {
    const REAL box[4] = {0x41240000, 0x41240000, part(across - 36, 0), part(down * 2 - 43, 1)};
    int hint;
    for (hint = 1; hint < HINTS; hint++) {
        DWORD status;
        canvas(ARGB, back);
        GdipSetTextRenderingHint(graphics, hint);
        status = GdipDrawString(graphics, text, -1, font, box, format, brush);
        say("touch ");
        say_dec(name);
        say(" ");
        say_hex(back);
        say(" ");
        say_dec((DWORD)hint);
        tell(status, back);
    }
}

static void clear(GPOBJ gothic, GPOBJ proportional, GPOBJ plain) {
    static const DWORD INK[] = {0xff2060a0, 0x40ff8020};
    static const DWORD BACK[] = {0x80204060, 0x40ff8020, 0xc0ff3000, 0x10ffffff, 0xfe808080};
    GPOBJ shapes = new_font(family_of(DRAWFONT, sizeof DRAWFONT), part(64, 0));
    GPOBJ large = new_font(gothic, part(24, 0));
    GPOBJ small = new_font(gothic, part(16, 0));
    GPOBJ wide = new_font(proportional, part(24, 0));
    DWORD ink;
    DWORD back;
    view(96, 88);
    touched(0, BACK[0], u"\u6f22g", large, plain, black);
    touched(1, BACK[0], u"\u6f22g", small, plain, black);
    touched(2, BACK[0], u"a b\u3042", wide, plain, black);
    touched(3, BACK[0], u"a\nb", small, plain, black);
    touched(4, BACK[0], u"ab\ncde\n\nf", small, plain, black);
    touched(5, BACK[0], u"  a  ", large, plain, black);
    touched(6, BACK[0], u" ", large, plain, black);
    view(200, 88);
    for (ink = 0; ink < 2; ink++) {
        GPOBJ brush = NULL;
        GdipCreateSolidFill(INK[ink], &brush);
        for (back = 0; back < 5; back++) {
            touched(7 + ink, BACK[back], u"FG", shapes, plain, brush);
        }
        GdipDeleteBrush(brush);
    }
}

/* 長方形の端の端数。 */
static void edges(GPOBJ gothic) {
    GPOBJ font = new_font(gothic, part(40, 0));
    GPOBJ format = new_format(FALSE, NO_WRAP);
    int side;
    int part32;
    view(112, 64);
    for (side = 0; side < 4; side++) {
        for (part32 = 0; part32 < 32; part32++) {
            REAL at[4];
            at[0] = part(20 * 32 + (side == 0 ? part32 : 0), 5);
            at[1] = part(10 * 32 + (side == 1 ? part32 : 0), 5);
            at[2] = part(50 * 32 + (side == 2 ? part32 : 0), 5);
            at[3] = part(20 * 32 + (side == 3 ? part32 : 0), 5);
            one("edge", (DWORD)side, (DWORD)part32, u"\u2588\u2588\u2588", font, at, format, part32 % 5 + 1);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    GPOBJ gothic = named(u"MS Gothic");
    overlaps(new_format(TRUE, NO_CLIP | NO_WRAP));
    clear(gothic, named(u"MS PGothic"), new_format(FALSE, 0));
    edges(gothic);
    view(WIDTH, HEIGHT);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
