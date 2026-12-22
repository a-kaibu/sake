/*
 * GDI+ の線のグラデーションの筆での塗りの格子。向き・繰り返し・行列・混ぜ方・ガンマ・長さの単位ごとに書く。
 */
#include "gdipline.h"
#include "gdipbmp.h"
#include "gdippaint.h"

/* 大きさが 2^(low - 127) からの、正の乱数。 */
static REAL positive(DWORD low, DWORD high) {
    return random_real(low, high) & 0x7fffffffu;
}

static DWORD random_color(void) {
    DWORD color = next_random() << 16 | next_random();
    DWORD kind = next_random() & 3u;
    return kind == 0 ? color : kind == 1 ? color & 0x00ffffffu : color | 0xff000000u;
}

/* 筆の長方形と行列。 */
static void say_brush(GPOBJ brush) {
    REAL rect[4] = {0, 0, 0, 0}, elements[6] = {0, 0, 0, 0, 0, 0};
    GPOBJ matrix = NULL;
    GdipCreateMatrix2(ONE, 0, 0, ONE, 0, 0, &matrix);
    GdipGetLineRect(brush, rect);
    GdipGetLineTransform(brush, matrix);
    GdipGetMatrixElements(matrix, elements);
    GdipDeleteMatrix(matrix);
    say_words(rect, 4);
    say_words(elements, 6);
}

/* 乱数の長方形と角の筆。 */
static GPOBJ random_brush(DWORD low, DWORD high, DWORD first, DWORD last, int wrap) {
    REAL rect[4];
    GPOBJ brush = NULL;
    rect[0] = random_real(126, 131);
    rect[1] = random_real(126, 131);
    rect[2] = positive(low, high);
    rect[3] = positive(low, high);
    GdipCreateLineBrushFromRectWithAngle(rect, first, last, random_real(127, 135), (BOOL)(next_random() & 1u), wrap, &brush);
    return brush;
}

/* `format` の絵を塗って、画素を書く。 */
static void paint(GPOBJ brush, DWORD format, int width, int height, DWORD mask) {
    open_canvas(format, width, height, mask);
    say("=");
    say_status(GdipFillRectangleI(painter, brush, 0, 0, width, height));
    say_canvas(0, 1);
    close_canvas();
}

/* 二点の筆の、二つの色と繰り返し。 */
static void points(void) {
    int i;
    for (i = 0; i < 48; i++) {
        int from[2], to[2];
        DWORD first, last;
        GPOBJ brush = NULL;
        gp_seed = (DWORD)i + 100u;
        from[0] = (int)(next_random() % 13u) - 3;
        from[1] = (int)(next_random() % 9u) - 3;
        to[0] = i % 3 == 0 ? from[0] : (int)(next_random() % 13u) - 3;
        to[1] = i % 3 == 1 ? from[1] : (int)(next_random() % 9u) - 3;
        first = random_color();
        last = random_color();
        GdipCreateLineBrushI(from, to, first, last, i % 4, &brush);
        say("points ");
        say_dec((DWORD)i);
        say_words(&first, 1);
        say_words(&last, 1);
        say_brush(brush);
        paint(brush, PARGB, 9, 5, 0);
        GdipDeleteBrush(brush);
    }
}

/* 乱数の角の筆の、長さの単位と倍率、色の並び。 */
static void turns(void) {
    int i;
    for (i = 0; i < 72; i++) {
        static const DWORD FORMS[6] = {PARGB, ARGB, RGB32, 0x00021006, 0x00021808, 0x0034400d};
        DWORD first, last, scale, unit, quality;
        GPOBJ brush;
        gp_seed = (DWORD)i + 300u;
        first = random_color();
        last = random_color();
        brush = random_brush(127, 133, first, last, i % 4);
        scale = positive(126, 127);
        unit = i % 2 == 0 ? 2u : 1u + next_random() % 6u;
        quality = next_random() % 5u;
        if (i < 24) {
            scale = ONE;
            unit = 2;
        }
        say("turns ");
        say_dec((DWORD)i);
        say_words(&first, 1);
        say_words(&last, 1);
        say_brush(brush);
        say_words(&scale, 1);
        say(" ");
        say_dec(unit);
        say(" ");
        say_dec(quality);
        say("=");
        open_canvas(FORMS[i % 6], 8, 4, 0xff);
        GdipSetPageUnit(painter, (int)unit);
        GdipSetPageScale(painter, scale);
        GdipSetCompositingQuality(painter, (int)quality);
        GdipSetRenderingOrigin(painter, (int)(next_random() % 5u), (int)(next_random() % 5u));
        say_status(GdipFillRectangle(painter, brush, 0, 0, 0x42c80000, 0x42c80000));
        say_canvas(0, 1);
        close_canvas();
        GdipDeleteBrush(brush);
    }
}

/* 混ぜ方とガンマ。長方形の大きさで、色の表の細かさが変わる。 */
static void mixes(void) {
    static const REAL SIDE[4] = {0x41800000, 0x42400000, 0x42c80000, 0x43960000};
    int side, kind, gamma;
    for (side = 0; side < 4; side++) {
        for (kind = 0; kind < 12; kind++) {
            for (gamma = 0; gamma < 2; gamma++) {
                REAL rect[4] = {0, 0, 0, 0}, values[6], places[6];
                DWORD first, last;
                GPOBJ brush = NULL;
                int count = kind % 6 + 1, i;
                gp_seed = (DWORD)(side * 100 + kind * 2 + gamma);
                rect[2] = SIDE[side];
                rect[3] = SIDE[side];
                first = random_color();
                last = random_color();
                GdipCreateLineBrushFromRect(rect, first, last, side % 2, kind % 4, &brush);
                for (i = 0; i < count; i++) {
                    static const REAL PLACE[6] = {0x00000000, 0x3e000000, 0x3ea00000, 0x3f000000, 0x3f000000, ONE};
                    places[i] = i == count - 1 ? ONE : PLACE[i];
                    values[i] = kind < 6 ? positive(124, 126) : random_color();
                }
                say("mix ");
                say_words(&rect[2], 1);
                say(" ");
                say_dec((DWORD)kind);
                say(" ");
                say_dec((DWORD)gamma);
                say_words(&first, 1);
                say_words(&last, 1);
                say(" ");
                if (kind == 11) {
                    say_dec(GdipSetLineSigmaBlend(brush, 0x3e800000, ONE));
                } else if (kind < 6) {
                    say_dec(GdipSetLineBlend(brush, values, places, count));
                } else {
                    say_dec(GdipSetLinePresetBlend(brush, values, places, count));
                }
                say_words(values, (DWORD)count);
                GdipSetLineGammaCorrection(brush, gamma);
                paint(brush, PARGB, side % 2 == 0 ? 80 : 1, side % 2 == 0 ? 1 : 80, 0);
                GdipDeleteBrush(brush);
            }
        }
    }
}

/* 0 から 1 に収まらない係数と、順の乱れた位置。 */
static void wilds(void) {
    int i, j;
    for (i = 0; i < 40; i++) {
        REAL rect[4] = {0, 0, 0x42000000, 0x42000000}, values[5], places[5];
        DWORD first, last;
        GPOBJ brush = NULL;
        int count = i % 5 + 1;
        gp_seed = (DWORD)i + 1000u;
        first = random_color() | 0x80000000u;
        last = random_color() | 0x40000000u;
        GdipCreateLineBrushFromRect(rect, first, last, 0, 0, &brush);
        for (j = 0; j < count; j++) {
            values[j] = i < 10 ? random_real(127, 129) : i < 20 ? random_real(130, 136) : random_real(120, 145);
            places[j] = j == 0 ? 0 : j == count - 1 ? ONE : random_real(124, 127) & 0x7fffffffu;
        }
        say("wild ");
        say_dec((DWORD)i);
        say_words(&first, 1);
        say_words(&last, 1);
        say(" ");
        say_dec(GdipSetLineBlend(brush, values, places, count));
        say_words(values, (DWORD)count);
        say_words(places, (DWORD)count);
        GdipSetLineGammaCorrection(brush, i % 3 == 2);
        paint(brush, PARGB, 34, 1, 0);
        GdipDeleteBrush(brush);
    }
}

/* 1 画素で色の表を何周もする細かい行列。 */
static void fines(void) {
    int i;
    for (i = 0; i < 24; i++) {
        REAL rect[4] = {0, 0, 0x41000000, 0x41000000};
        REAL across, down;
        GPOBJ brush = NULL;
        gp_seed = (DWORD)i + 700u;
        across = random_real(104, 116);
        down = random_real(104, 116);
        GdipCreateLineBrushFromRect(rect, 0xff102030, 0xfff0e0d0, i % 4, i / 4 % 2, &brush);
        GdipTranslateLineTransform(brush, i % 3 == 0 ? across : ONE, i % 5 == 0 ? down : ONE, 0);
        GdipScaleLineTransform(brush, across, down, 0);
        say("fine ");
        say_dec((DWORD)i);
        say_brush(brush);
        paint(brush, RGB32, 7, 3, 0);
        GdipDeleteBrush(brush);
    }
}

/* 行列の潰れた筆と、描く先の色の並びと、塗る長方形。 */
static void voids(void) {
    static const DWORD FORMS[4] = {0x00030803, 0x00021006, 0x00022009, 0x0034400d};
    static const int BOX[4][4] = {{0, 0, 3, 2}, {5, 0, 1, 1}, {1, 1, 0, 1}, {0, 0, 0x7fffffff, 1}};
    int form, box, mode;
    for (form = 0; form < 4; form++) {
        for (box = 0; box < 4; box++) {
            for (mode = 3; mode <= 4; mode++) {
                REAL rect[4] = {0, 0, 0x41000000, 0x41000000};
                GPOBJ brush = NULL;
                gp_seed = (DWORD)(form * 8 + box * 2 + mode);
                GdipCreateLineBrushFromRect(rect, 0xff102030, 0x80f0e0d0, 2, 0, &brush);
                GdipScaleLineTransform(brush, 0, ONE, 0);
                open_canvas(FORMS[form], 3, 2, 0xff);
                GdipSetSmoothingMode(painter, mode);
                say("void ");
                say_dec((DWORD)form);
                say(" ");
                say_dec((DWORD)box);
                say(" ");
                say_dec((DWORD)mode);
                say("=");
                say_status(GdipFillRectangleI(painter, brush, BOX[box][0], BOX[box][1], BOX[box][2], BOX[box][3]));
                say_canvas(0, 1);
                close_canvas();
                GdipDeleteBrush(brush);
            }
        }
    }
}

/* 極端な行列と、裏返せない行列。 */
static void extremes(void) {
    static const REAL SCALE[8] = {0, 0x2e800000, 0x38000000, 0x47000000, 0x4f000000, 0x6e800000, 0x7f800000, 0x7fc00000};
    int i, j;
    gp_seed = 900;
    for (i = 0; i < 8; i++) {
        for (j = 0; j < 4; j++) {
            REAL rect[4] = {0, 0, 0x41000000, 0x41000000};
            GPOBJ brush = NULL;
            GdipCreateLineBrushFromRect(rect, 0xff102030, 0x80f0e0d0, 2, j, &brush);
            say("extreme ");
            say_dec((DWORD)i);
            say(" ");
            say_dec((DWORD)j);
            if (j < 2) {
                say(" ");
                say_dec(GdipScaleLineTransform(brush, SCALE[i], j == 0 ? ONE : SCALE[i], 0));
            } else {
                say(" ");
                say_dec(GdipTranslateLineTransform(brush, SCALE[i], ONE, j - 2));
            }
            say_brush(brush);
            paint(brush, 0x00021808, 5, 2, 0x55);
            GdipDeleteBrush(brush);
        }
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    points();
    turns();
    mixes();
    extremes();
    wilds();
    fines();
    voids();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
