/*
 * 画素で整数になる移動だけのワールド変換の下の GdipDrawString の描く画素と GdipMeasureString の答えを測る。
 * 書体、文字の滑らかさ、長さの単位と倍率の組を通す。
 */
#include "gdiplus.h"
#include "gdipshow.h"

IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ g, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ g);

IMPORT DWORD WINAPI GdipMeasureString(GPOBJ g, const U16 *text, int length, GPOBJ font, const REAL *rect, GPOBJ format, REAL *out_rect, int *fitted, int *lines);

static GPOBJ typographic, plain;

/* 移動の下で測った長方形と字の数と行の数。 */
static void measured(int x, int y, GPOBJ font) {
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    REAL box[4] = {0, 0, 0, 0};
    int fitted = 0, lines = 0, i;
    DWORD status;
    GdipResetWorldTransform(graphics);
    GdipTranslateWorldTransform(graphics, part(x, 5), part(y, 5), 0);
    status = GdipMeasureString(graphics, u"Ag\u6f22", -1, font, AT, plain, box, &fitted, &lines);
    say("measured ");
    say_status(status);
    for (i = 0; i < 4; i++) {
        say(" ");
        say_hex(box[i]);
    }
    say(" ");
    say_dec((DWORD)fitted);
    say(" ");
    say_dec((DWORD)lines);
    end_line();
}

/* 1/32 単位の移動 (x, y) を足して描く。 */
static void shifted(const char *name, DWORD n, int x, int y, GPOBJ font, GPOBJ format, int hint) {
    static const REAL AT[4] = {0x41200000, 0x41200000, 0, 0};
    GdipResetWorldTransform(graphics);
    GdipTranslateWorldTransform(graphics, part(x, 5), part(y, 5), 0);
    one(name, n, (DWORD)x, u"Ag\u6f22", font, AT, format, hint);
}

static void moves(GPOBJ gothic, GPOBJ proportional, const int (*at)[2], DWORD count) {
    GPOBJ font = new_font(gothic, part(16, 0));
    GPOBJ wide = new_font(proportional, part(23, 0));
    DWORD i;
    int hint;
    for (i = 0; i < count; i++) {
        for (hint = 1; hint < HINTS; hint++) {
            shifted("mono", i, at[i][0], at[i][1], font, plain, hint);
            shifted("prop", i, at[i][0], at[i][1], wide, typographic, hint);
        }
    }
    for (i = 0; i < count; i++) {
        measured(at[i][0], at[i][1], font);
    }
    GdipDeleteFont(font);
    GdipDeleteFont(wide);
}

/* 1/32 単位の移動。画素の単位では整数、倍率 2 のポイントでは 3 の倍数で画素の整数になる。 */
static const int PIXEL_MOVES[][2] = {{0, 0}, {32, 64}, {-64, -96}, {320, 160}};
static const int POINT_MOVES[][2] = {{0, 0}, {96, 192}, {-96, -288}, {384, 96}};

void entry(void) {
    DWORD token;
    GPOBJ gothic, proportional;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = show_start();
    gothic = named(u"MS Gothic");
    proportional = named(u"MS PGothic");
    typographic = new_format(TRUE, NO_CLIP | NO_WRAP);
    plain = new_format(FALSE, 0);
    view(112, 64);
    moves(gothic, proportional, PIXEL_MOVES, sizeof PIXEL_MOVES / sizeof PIXEL_MOVES[0]);
    /* 単位がポイントで倍率が 2 なら、移動の量も同じ単位と倍率で画素になる */
    GdipSetPageUnit(graphics, 3);
    GdipSetPageScale(graphics, 0x40000000);
    view(WIDTH, HEIGHT);
    moves(gothic, proportional, POINT_MOVES, sizeof POINT_MOVES / sizeof POINT_MOVES[0]);
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
