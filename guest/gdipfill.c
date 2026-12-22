/*
 * GDI+ の長方形の塗り (GdipFillRectangle・GdipFillRectangleI) の格子。
 *
 * 描く先の色の並びと色の混ぜ方の質と筆の不透明度の組、縁の滑らかさ、網かけの全ての形と原点を、
 * 塗った後の画素のバイトで書く。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdippaint.h"

#define COLORS 5
static const DWORD COLOR[COLORS] = {0xff204080, 0x80c08020, 0x00ffffff, 0x01ffffff, 0xfe102030};

/* 色の並び・質・色。 */
static void qualities(void) {
    int f, q, c;
    for (f = 0; f < PAINTS; f++) {
        for (c = 0; c < COLORS; c++) {
            for (q = 0; q < 5; q++) {
                GPOBJ brush = solid(COLOR[c]);
                gp_seed = (DWORD)(f * 100 + c * 10);
                open_canvas(PAINT[f], 6, 3, 0xff);
                GdipSetCompositingQuality(painter, q);
                say("quality");
                say_words(&PAINT[f], 1);
                say_words(&COLOR[c], 1);
                say(" ");
                say_dec((DWORD)q);
                say("=");
                say_status(GdipFillRectangleI(painter, brush, 1, 1, 4, 2));
                say_canvas(0, 1);
                close_canvas();
                GdipDeleteBrush(brush);
            }
        }
    }
}

/* 縁を滑らかにした塗り。 */
static void smooth(void) {
    int f, q, m, c;
    for (f = 0; f < PAINTS; f++) {
        for (c = 0; c < 2; c++) {
            for (m = 4; m <= 5; m++) {
                for (q = 0; q <= 2; q += 2) {
                    GPOBJ brush = solid(COLOR[c]);
                    gp_seed = (DWORD)(f * 100 + c * 10 + 5);
                    open_canvas(PAINT[f], 6, 3, 0xff);
                    GdipSetCompositingQuality(painter, q);
                    GdipSetSmoothingMode(painter, m);
                    say("smooth");
                    say_words(&PAINT[f], 1);
                    say_words(&COLOR[c], 1);
                    say(" ");
                    say_dec((DWORD)m);
                    say(" ");
                    say_dec((DWORD)q);
                    say("=");
                    /* 0.625, 0.375, 3.75, 1.5 */
                    say_status(GdipFillRectangle(painter, brush, 0x3f200000, 0x3ec00000, 0x40700000, 0x3fc00000));
                    say_canvas(0, 1);
                    close_canvas();
                    GdipDeleteBrush(brush);
                }
            }
        }
    }
}

/* 網かけ。 */
static void hatches(void) {
    static const DWORD FORMS[5] = {0x0026200a, 0x00022009, 0x00021006, 0x00030803, 0x001c400e};
    static const int STYLES[6] = {0, 3, 5, 12, 18, 40};
    static const DWORD PAIR[3][2] = {{0xffe04010, 0xff102030}, {0x80ff8000, 0xc00040ff}, {0x40ffffff, 0x00000000}};
    GPOBJ brush;
    int s, f, p, q;
    for (s = 0; s <= 52; s++) {
        GdipCreateHatchBrush(s, 0xffffffff, 0xff000000, &brush);
        open_canvas(ARGB, 8, 8, 0);
        say("hatch ");
        say_dec((DWORD)s);
        say("=");
        say_status(GdipFillRectangleI(painter, brush, 0, 0, 8, 8));
        say_canvas(0, 4);
        close_canvas();
        GdipDeleteBrush(brush);
    }
    for (f = 0; f < 5; f++) {
        for (s = 0; s < 6; s++) {
            for (p = 0; p < 3; p++) {
                for (q = 0; q <= 2; q += 2) {
                    GdipCreateHatchBrush(STYLES[s], PAIR[p][0], PAIR[p][1], &brush);
                    gp_seed = (DWORD)(f * 100 + s * 10 + p);
                    open_canvas(FORMS[f], 9, 4, 0xff);
                    GdipSetCompositingQuality(painter, q);
                    GdipSetRenderingOrigin(painter, s * 3 - 7, p - 4);
                    GdipSetSmoothingMode(painter, s == 5 ? 4 : 3);
                    say("mesh");
                    say_words(&FORMS[f], 1);
                    say(" ");
                    say_dec((DWORD)STYLES[s]);
                    say_words(PAIR[p], 2);
                    say(" ");
                    say_dec((DWORD)q);
                    say("=");
                    /* 0.75, 0, 7.5, 4 */
                    say_status(GdipFillRectangle(painter, brush, 0x3f400000, 0, 0x40f00000, 0x40800000));
                    say_canvas(0, 1);
                    close_canvas();
                    GdipDeleteBrush(brush);
                }
            }
        }
    }
}

/* NULL と、貸し出している絵。 */
static void refusals(void) {
    GPOBJ brush = solid(0xff112233);
    BITMAPDATA data;
    refused("early", GdipFillRectangleI(NULL, NULL, 0, 0, 1, 1));
    open_canvas(ARGB, 4, 2, 0);
    refused("null_brush", GdipFillRectangleI(painter, NULL, 0, 0, 1, 1));
    refused("null_graphics", GdipFillRectangle(NULL, brush, 0, 0, ONE, ONE));
    refused("empty", GdipFillRectangleI(painter, brush, 0, 0, 0, 0));
    refused("negative", GdipFillRectangleI(painter, brush, 3, 1, -2, -1));
    refused("huge", GdipFillRectangleI(painter, brush, -0x40000000, -0x40000000, 0x7fffffff, 0x7fffffff));
    say("canvas=");
    say_canvas(0, 1);
    refused("lock", GdipBitmapLockBits(canvas, NULL, 3, ARGB, &data));
    refused("locked", GdipFillRectangleI(painter, brush, 0, 0, 1, 1));
    refused("locked_empty", GdipFillRectangleI(painter, brush, 0, 0, 0, 1));
    refused("locked_outside", GdipFillRectangleI(painter, brush, 9, 9, 1, 1));
    refused("locked_huge", GdipFillRectangleI(painter, brush, 0, 0, 0x7fffffff, 1));
    refused("locked_null", GdipFillRectangleI(painter, NULL, 0, 0, 1, 1));
    refused("unlock", GdipBitmapUnlockBits(canvas, &data));
    refused("after", GdipFillRectangleI(painter, brush, 0, 0, 1, 1));
    close_canvas();
    GdipDeleteBrush(brush);
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    refused("before", GdipFillRectangleI(NULL, NULL, 0, 0, 1, 1));
    token = gp_start();
    qualities();
    smooth();
    hatches();
    refusals();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
