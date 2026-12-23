/* GdipDrawString の描く色を、筆・背景・絵の色の並び・コントラスト・合成の質の組で測る。 */
#include "gdiplus.h"
#include "gdipshow.h"
#include "drawfont.h"

IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ graphics, int quality);
IMPORT DWORD WINAPI GdipSetTextContrast(GPOBJ graphics, DWORD value);
IMPORT DWORD WINAPI GdipGetTextContrast(GPOBJ graphics, DWORD *value);

/* 色と、絵の色の並びと、コントラスト。 */
static void colors(GPOBJ gothic, GPOBJ drawn) {
    GPOBJ typographic = new_format(TRUE, NO_CLIP | NO_WRAP);
    static const DWORD INK[] = {0xff000000, 0xffffffff, 0xffff0000, 0xff808080, 0xff2060a0, 0x80000000, 0x80ffffff, 0x40ff8020, 0x00ff8020};
    static const DWORD BACK[] = {0xffffffff, 0xff000000, 0xff4080c0, 0x00000000, 0x80204060, 0x00ffffff};
    static const DWORD LAYOUT[] = {ARGB, RGB32, PARGB};
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    GPOBJ font = new_font(gothic, part(24, 0));
    GPOBJ small = new_font(gothic, part(16, 0));
    GPOBJ shapes = new_font(drawn, part(64, 0));
    DWORD ink;
    DWORD back;
    DWORD which;
    DWORD contrast;
    int hint;
    for (which = 0; which < 3; which++) {
        view(which < 2 ? 56 : 128, which < 2 ? 48 : 80);
        for (ink = 0; ink < sizeof INK / sizeof INK[0]; ink++) {
            GPOBJ brush = NULL;
            GdipCreateSolidFill(INK[ink], &brush);
            for (back = 0; back < (sizeof BACK / sizeof BACK[0]) * 3 * 3; back++) {
                DWORD layout = back / 3 % 3;
                DWORD under = BACK[back / 9];
                DWORD status;
                hint = (int)(back % 3) * 2 + 1;
                canvas(LAYOUT[layout], under);
                GdipSetTextRenderingHint(graphics, hint);
                status = GdipDrawString(graphics, which == 2 ? u"FG" : u"\u6f22g", -1, which == 0 ? font : which == 1 ? small : shapes, AT, typographic, brush);
                say("color ");
                say_dec(which);
                say(" ");
                say_dec(ink);
                say(" ");
                say_dec(back / 9);
                say(" ");
                say_dec(layout);
                say(" ");
                say_dec((DWORD)hint);
                tell(status, under);
            }
            GdipDeleteBrush(brush);
        }
    }
    canvas(ARGB, WHITE);
    for (contrast = 0; contrast < 15; contrast++) {
        DWORD held = UNSET;
        DWORD status = GdipSetTextContrast(graphics, contrast);
        say("contrast ");
        say_dec(contrast);
        say(" ");
        say_dec(status);
        say(" ");
        say_dec(GdipGetTextContrast(graphics, &held));
        say(" ");
        say_hex(held);
        end_line();
        one("contrast", contrast, 0, u"FG", shapes, AT, typographic, 3);
        one("contrast", contrast, 1, u"FG", shapes, AT, typographic, 5);
    }
    GdipSetTextContrast(graphics, 4);
    for (contrast = 0; contrast < 5; contrast++) {
        GdipSetCompositingQuality(graphics, (int)contrast);
        for (hint = 1; hint < HINTS; hint += 2) {
            one("quality", contrast, 0, u"\u6f22g", font, AT, typographic, hint);
        }
    }
    GdipSetCompositingQuality(graphics, 0);
    view(WIDTH, HEIGHT);
    GdipDeleteFont(font);
    GdipDeleteFont(small);
    GdipDeleteFont(shapes);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    DWORD token = show_start();
    colors(named(u"MS Gothic"), family_of(DRAWFONT, sizeof DRAWFONT));
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
