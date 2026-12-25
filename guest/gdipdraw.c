/*
 * GDI+ の線 (GdipDrawLineI) の格子。太さと単位・縁の滑らかさ・長さの単位・色の並びごとに書く。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdippaint.h"

IMPORT DWORD WINAPI GdipCreatePen1(DWORD color, REAL width, int unit, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeletePen(GPOBJ pen);
IMPORT DWORD WINAPI GdipDrawLineI(GPOBJ graphics, GPOBJ pen, int x1, int y1, int x2, int y2);

static void say_ints(const int *values, int count) {
    int i;
    for (i = 0; i < count; i++) {
        say(" ");
        if (values[i] < 0) {
            say("-");
        }
        say_dec(values[i] < 0 ? 0u - (DWORD)values[i] : (DWORD)values[i]);
    }
}

/* 線を引いて、不透明度だけを書く。 */
static void draw(REAL width, int unit, DWORD color, int mode, const int *ends) {
    GPOBJ pen = NULL;
    GdipCreatePen1(color, width, unit, &pen);
    say_ints(&mode, 1);
    say_ints(ends, 4);
    GdipSetSmoothingMode(painter, mode);
    SetLastError(MARK);
    say("=");
    say_status(GdipDrawLineI(painter, pen, ends[0], ends[1], ends[2], ends[3]));
    say_canvas(3, 4);
    GdipDeletePen(pen);
}

static int between(int low, int high) {
    return low + (int)(next_random() % (DWORD)(high - low + 1));
}

/* 太さ 1 の線。絵の外の端と、絵より長い線も入る。 */
static void thins(void) {
    int i;
    for (i = 0; i < 210; i++) {
        int ends[4], reach = i < 90 ? 0 : i < 150 ? 6 : i < 190 ? 60 : 5000;
        gp_seed = (DWORD)i;
        ends[0] = between(-reach, 8 + reach);
        ends[1] = between(-reach, 6 + reach);
        ends[2] = i % 10 == 0 ? ends[0] : between(-reach, 8 + reach);
        ends[3] = i % 10 == 1 ? ends[1] : i % 10 == 2 ? ends[1] + ends[2] - ends[0] : i % 10 == 3 ? ends[1] - ends[2] + ends[0] : between(-reach, 6 + reach);
        open_canvas(PARGB, 9, 7, 0);
        say("thin");
        draw(ONE, i % 2 == 0 ? 0 : 2, i % 7 == 6 ? 0x80ffffff : 0xffffffff, 3 + i % 3, ends);
        close_canvas();
    }
}

/* 太い線と細い線。 */
static void wides(void) {
    static const REAL WIDTH[12] = {0, 0xbf800000, 0x3f000000, 0x3f800001, 0x3fc00000, 0x3fc00001, 0x40000000, 0x40400000, 0xc0400000, 0x40966666, 0x41200000, 0x7fc00000};
    int i;
    for (i = 0; i < 168; i++) {
        int ends[4], unit = i / 12 % 7;
        gp_seed = (DWORD)i + 500u;
        ends[0] = between(-3, 14);
        ends[1] = between(-3, 10);
        ends[2] = i % 11 == 0 ? ends[0] : between(-3, 14);
        ends[3] = i % 11 == 1 ? ends[1] : between(-3, 10);
        unit = unit == 1 ? 0 : unit;
        open_canvas(PARGB, 12, 8, 0);
        say("wide");
        say_words(&WIDTH[i % 12], 1);
        say_ints(&unit, 1);
        draw(WIDTH[i % 12], unit, i % 5 == 4 ? 0x80ffffff : 0xffffffff, 3 + i / 2 % 3, ends);
        close_canvas();
    }
}

/* 長さの単位と倍率。 */
static void pages(void) {
    int i;
    for (i = 0; i < 90; i++) {
        int ends[4], page = i % 5 + 2, unit = i % 3 == 0 ? 0 : 1 + i % 6;
        REAL scale, width;
        gp_seed = (DWORD)i + 800u;
        scale = page == 4 ? random_real(121, 122) & 0x7fffffffu : random_real(125, 128) & 0x7fffffffu;
        width = random_real(125, 129) & 0x7fffffffu;
        unit = unit == 1 ? 2 : unit;
        width = i % 9 == 4 ? width | 0x80000000u : i % 9 == 5 ? 0 : width;
        ends[0] = between(-3, 16);
        ends[1] = between(-3, 12);
        ends[2] = between(-3, 16);
        ends[3] = between(-3, 12);
        open_canvas(PARGB, 12, 8, 0);
        say("page");
        say_words(&scale, 1);
        say_ints(&page, 1);
        say_words(&width, 1);
        say_ints(&unit, 1);
        GdipSetPageUnit(painter, page);
        GdipSetPageScale(painter, scale);
        draw(width, unit, 0xffffffff, 3 + i / 2 % 2, ends);
        close_canvas();
    }
}

/* 描く先の色の並びと、色の混ぜ方の質。 */
static void forms(void) {
    int form, k;
    for (form = 0; form < PAINTS; form++) {
        for (k = 0; k < 24; k++) {
            static const int ENDS[6][4] = {{0, 0, 6, 2}, {5, 0, 1, 2}, {9, 9, 12, 14}, {-4, 1, 30, 1}, {2, 2, 5, 0}, {8, 0, 8, 2}};
            const int *ends = ENDS[k % 6];
            int quality = k / 2 % 4, mode = k / 4 % 2 + 3, wide = k / 8 % 3;
            GPOBJ pen = NULL;
            gp_seed = (DWORD)(form * 24 + k);
            GdipCreatePen1(k % 3 == 0 ? 0xffc08040 : k % 3 == 1 ? 0x60c08040 : 0x00c08040, wide == 1 ? 0x40400000 : ONE, wide == 2 ? 4 : 0, &pen);
            open_canvas(PAINT[form], 7, 3, 0xff);
            GdipSetCompositingQuality(painter, quality);
            GdipSetSmoothingMode(painter, mode);
            GdipSetRenderingOrigin(painter, 1, 2);
            say("form");
            say_ints(&form, 1);
            say_ints(&k, 1);
            say("=");
            say_status(GdipDrawLineI(painter, pen, ends[0], ends[1], ends[2], ends[3]));
            say_canvas(0, 1);
            close_canvas();
            GdipDeletePen(pen);
        }
    }
}

/* 絵より遥かに長く、絵の中を通る線。 */
static void longs(void) {
    int i;
    for (i = 0; i < 120; i++) {
        int ends[4], reach = 8 + i / 6;
        gp_seed = (DWORD)i + 900u;
        ends[0] = 3 - between(0, 1 << reach);
        ends[1] = 2 - between(-1 << (reach - 1), 1 << reach);
        ends[2] = 3 + (i % 3 == 0 ? 3 - ends[0] : between(0, 1 << (reach - i % 4)));
        ends[3] = 2 + (i % 3 == 0 ? 2 - ends[1] : between(-1 << (reach - i % 4), 1 << (reach - 1)));
        open_canvas(PARGB, 7, 5, 0);
        say("long");
        say_ints(&reach, 1);
        draw(i % 2 == 0 ? ONE : 0x40a00000, 0, 0xffffffff, 3 + i / 2 % 3, ends);
        close_canvas();
    }
}

/* 貸し出し中の絵への線の状態。絵に触れる線だけが断られる。 */
static void touches(void) {
    static const REAL WIDTH[7] = {0, 0x3f000000, ONE, 0x40000000, 0x40400001, 0xbf000000, 0x4e800000};
    static const int UNIT[4] = {0, 2, 3, 6};
    static const int ENDS[16][4] = {
        {-1, 3, -1, 8}, {-2, 3, -2, 8}, {-3, 3, -3, 8}, {-4, 3, -4, 8}, {3, -2, 8, -2}, {3, -3, 8, -3}, {8, 3, 8, 8}, {9, 3, 9, 8},
        {10, 3, 10, 8}, {3, 8, 8, 8}, {3, 9, 8, 9}, {3, 10, 8, 10}, {0, 0, 1, 0}, {5, 5, 5, 5}, {0x40000040, 1, 0x40000040, 2}, {-0x3fffffc0, 1, 0x40, 2},
    };
    static const REAL SCALE[4] = {ONE, 0x40000000, 0x3a1c4000, 0x3a1c4001};
    const int rect[4] = {0, 0, 2, 2};
    BITMAPDATA data;
    int scale, unit, width, k;
    open_canvas(PARGB, 8, 8, 0);
    GdipBitmapLockBits(canvas, rect, 3, PARGB, &data);
    for (scale = 0; scale < 4; scale++) {
        GdipSetPageUnit(painter, 2);
        GdipSetPageScale(painter, SCALE[scale]);
        for (unit = 0; unit < 4; unit++) {
            for (width = 0; width < 7; width++) {
                GPOBJ pen = NULL;
                GdipCreatePen1(0xffffffff, WIDTH[width], UNIT[unit], &pen);
                say("touch");
                say_words(&SCALE[scale], 1);
                say_ints(&UNIT[unit], 1);
                say_words(&WIDTH[width], 1);
                say("=");
                for (k = 0; k < 16; k++) {
                    say_status(GdipDrawLineI(painter, pen, ENDS[k][0], ENDS[k][1], ENDS[k][2], ENDS[k][3]));
                }
                say("\n");
                GdipDeletePen(pen);
            }
        }
    }
    GdipBitmapUnlockBits(canvas, &data);
    close_canvas();
}

/* 正しくない引数、貸し出し中の絵、大きすぎる座標。 */
static void refusals(void) {
    static const int FAR_ENDS[12][4] = {
        {0, 0, 0x7fffffff, 0}, {0, 0, 0, 0x7fffffff}, {-0x7fffffff - 1, 0, 0x7fffffff, 3}, {0, 0, 0x40000000, 0x40000000}, {0, 0, 0x8000000, 3},
        {0, 0, 0x7ffffff, 3}, {0, 0, 0x4000000, 0x2000000}, {-0x1000000, -0x1000000, 0x1000000, 0x1000000}, {0x7fffffff, 1, 0x7fffffff, 2}, {2, 2, 2, 2},
        {-100000, -70000, 100000, 70001}, {-0x2000000, 1, 0x2000000, 2},
    };
    GPOBJ pen = NULL;
    int i, mode, wide;
    GdipCreatePen1(0xffffffff, ONE, 0, &pen);
    open_canvas(PARGB, 4, 3, 0);
    refused("null_graphics", GdipDrawLineI(NULL, pen, 0, 0, 1, 1));
    refused("null_pen", GdipDrawLineI(painter, NULL, 0, 0, 1, 1));
    for (i = 0; i < 12; i++) {
        for (mode = 3; mode <= 4; mode++) {
            for (wide = 0; wide < 2; wide++) {
                close_canvas();
                open_canvas(PARGB, 4, 3, 0);
                say("far");
                say_ints(&wide, 1);
                draw(wide ? 0x40400000 : ONE, 0, 0xffffffff, mode, FAR_ENDS[i]);
            }
        }
    }
    for (i = 0; i < 4; i++) {
        static const int IN[4][4] = {{0, 0, 2, 2}, {2, 2, 2, 2}, {30, 30, 40, 40}, {-0x7fffffff - 1, 0, 0x7fffffff, 3}};
        BITMAPDATA data;
        const int rect[4] = {0, 0, 2, 2};
        close_canvas();
        open_canvas(PARGB, 4, 3, 0);
        GdipBitmapLockBits(canvas, rect, 3, PARGB, &data);
        say("locked");
        draw(ONE, 0, 0xffffffff, 3, IN[i]);
        GdipBitmapUnlockBits(canvas, &data);
        draw(ONE, 0, 0xffffffff, 3, IN[i]);
    }
    close_canvas();
    GdipDeletePen(pen);
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    thins();
    wides();
    pages();
    forms();
    longs();
    touches();
    refusals();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
