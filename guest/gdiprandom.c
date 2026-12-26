/*
 * GDI+ の描く先の状態へ、乱数の呼び出しの列を当てる。
 *
 * 絵から描く先を作って消し、描き方の設定と単位と倍率と原点を書き、状態の保存と復元と入れ物、移動と拡大の変換、切り抜きを呼んで、
 * 長方形を塗る。一回ごとに、答えと、全ての描く先の読める設定と切り抜きの範囲と、絵の画素の要約を書く。列は決まった種から作るので、どこで動かしても同じ。
 */
#define OUT_HELD 2048
#include "gdiplus.h"
#include "gdipbmp.h"

IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ graphics);
IMPORT DWORD WINAPI GdipFlush(GPOBJ graphics, int intention);
IMPORT DWORD WINAPI GdipCreateSolidFill(DWORD color, GPOBJ *made);
IMPORT DWORD WINAPI GdipFillRectangleI(GPOBJ graphics, GPOBJ brush, int x, int y, int width, int height);
IMPORT DWORD WINAPI GdipSetRenderingOrigin(GPOBJ graphics, int x, int y);
IMPORT DWORD WINAPI GdipGetRenderingOrigin(GPOBJ graphics, int *x, int *y);
IMPORT DWORD WINAPI GdipSetCompositingQuality(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetCompositingQuality(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetInterpolationMode(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetSmoothingMode(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetSmoothingMode(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetTextRenderingHint(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetTextRenderingHint(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetTextContrast(GPOBJ graphics, DWORD value);
IMPORT DWORD WINAPI GdipGetTextContrast(GPOBJ graphics, DWORD *value);
IMPORT DWORD WINAPI GdipSetPageUnit(GPOBJ graphics, int value);
IMPORT DWORD WINAPI GdipGetPageUnit(GPOBJ graphics, int *value);
IMPORT DWORD WINAPI GdipSetPageScale(GPOBJ graphics, REAL scale);
IMPORT DWORD WINAPI GdipGetPageScale(GPOBJ graphics, REAL *scale);

IMPORT DWORD WINAPI GdipSaveGraphics(GPOBJ graphics, DWORD *state);
IMPORT DWORD WINAPI GdipRestoreGraphics(GPOBJ graphics, DWORD state);
IMPORT DWORD WINAPI GdipBeginContainer2(GPOBJ graphics, DWORD *state);
IMPORT DWORD WINAPI GdipEndContainer(GPOBJ graphics, DWORD state);
IMPORT DWORD WINAPI GdipTranslateWorldTransform(GPOBJ graphics, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipScaleWorldTransform(GPOBJ graphics, REAL x, REAL y, int order);
IMPORT DWORD WINAPI GdipResetWorldTransform(GPOBJ graphics);
IMPORT DWORD WINAPI GdipSetClipRectI(GPOBJ graphics, int x, int y, int width, int height, int mode);
IMPORT DWORD WINAPI GdipResetClip(GPOBJ graphics);
IMPORT DWORD WINAPI GdipTranslateClip(GPOBJ graphics, REAL x, REAL y);
IMPORT DWORD WINAPI GdipGetClipBounds(GPOBJ graphics, REAL *rect);
IMPORT DWORD WINAPI GdipGetVisibleClipBounds(GPOBJ graphics, REAL *rect);

enum { CREATE, DELETE, SETTING, SCALE, ORIGIN, FILL, FLUSH, KEEP, BACK, WORLD, CLIP, ACTS };
/* 一つの描く先で覚える保存の番号の数。 */
enum { KEPT = 4 };
/* 描く先の数・一つの列の手の数・絵の一辺。 */
enum { PLACES = 3, STEPS = 120, SIDE = 16 };

typedef struct {
    DWORD act, at, which, value, x, y, w, h;
} OP;

#include "sequence.h"

typedef DWORD(WINAPI *SETTER)(GPOBJ graphics, int value);
typedef DWORD(WINAPI *GETTER)(GPOBJ graphics, int *value);

static GPOBJ bitmaps[PLACES], graphics[PLACES], brush;
static DWORD pixels[PLACES][SIDE * SIDE];
/* 保存と入れ物の番号。入れ物は kind が 1。 */
static DWORD slots[PLACES][KEPT], kinds[PLACES][KEPT];
/* 単精度のビットの移動の量 (0, 1, -2, 0.5, 3.25, -1.5) と、正の拡大率 (1, 2, 0.5, 1.5, 0.75, 3)。 */
static const DWORD SHIFTS[6] = {0, 0x3f800000, 0xc0000000, 0x3f000000, 0x40500000, 0xbfc00000};
static const DWORD SIZES[6] = {0x3f800000, 0x40000000, 0x3f000000, 0x3fc00000, 0x3f400000, 0x40400000};

/* 単精度のビットの倍率 (負・0・小さすぎ・大きすぎ・NaN を含む)。 */
static const DWORD SCALES[] = {0x3f800000, 0x3f000000, 0x40000000, 0x40400000, 0, 0xbf800000, 0x2edbe6ff, 0x3089705f, 0x30897060, 0x4e6e6b28, 0x4e6e6b29, 0x7fc00000, 0x3fc00000, 0x3a83126f};

static DWORD WINAPI set_contrast(GPOBJ g, int value) {
    return GdipSetTextContrast(g, (DWORD)value);
}

static DWORD WINAPI get_contrast(GPOBJ g, int *value) {
    DWORD got = (DWORD)*value;
    DWORD status = GdipGetTextContrast(g, &got);
    *value = (int)got;
    return status;
}

static void plan(OP *op) {
    op->act = roll(ACTS);
    op->at = roll(PLACES);
    op->which = roll(6);
    op->act = op->act == FILL || roll(5) != 0 ? op->act : FILL;
    op->value = roll(17);
    op->x = roll(20);
    op->y = roll(20);
    op->w = roll(14);
    op->h = roll(14);
}

static void number(DWORD value) {
    put(" ");
    put_hex(value);
}

static void run(const OP *op) {
    static const SETTER SET[6] = {GdipSetCompositingQuality, GdipSetInterpolationMode, GdipSetSmoothingMode, GdipSetTextRenderingHint, GdipSetPageUnit, set_contrast};
    GPOBJ g = graphics[op->at];
    put("act");
    number(op->act);
    number(op->at);
    if (op->act == CREATE) {
        if (g == NULL) {
            number(GdipGetImageGraphicsContext(bitmaps[op->at], &graphics[op->at]));
        }
    } else if (op->act == DELETE) {
        number(GdipDeleteGraphics(g));
        graphics[op->at] = NULL;
    } else if (op->act == SETTING) {
        number(op->which);
        number(SET[op->which](g, (int)op->value - 3));
    } else if (op->act == SCALE) {
        number(GdipSetPageScale(g, (REAL)SCALES[op->value % (sizeof SCALES / sizeof *SCALES)]));
    } else if (op->act == ORIGIN) {
        number(GdipSetRenderingOrigin(g, (int)op->x - 10, (int)op->y - 10));
    } else if (op->act == FILL) {
        number(GdipFillRectangleI(g, brush, (int)op->x - 4, (int)op->y - 4, (int)op->w - 2, (int)op->h - 2));
    } else if (op->act == FLUSH) {
        number(GdipFlush(g, (int)op->value % 3));
    } else if (op->act == KEEP) {
        DWORD slot = op->value % KEPT, state = 0;
        number(op->which);
        kinds[op->at][slot] = op->which & 1;
        number((op->which & 1) != 0 ? GdipBeginContainer2(g, &state) : GdipSaveGraphics(g, &state));
        slots[op->at][slot] = state;
    } else if (op->act == BACK) {
        /* 番号の種類と違う戻し方と、戻した後の番号も試す */
        DWORD slot = op->value % KEPT, contained = (op->which == 0) != (kinds[op->at][slot] != 0);
        number(contained);
        number(contained != 0 ? GdipEndContainer(g, slots[op->at][slot]) : GdipRestoreGraphics(g, slots[op->at][slot]));
    } else if (op->act == WORLD) {
        number(op->which);
        if (op->which == 0) {
            number(GdipResetWorldTransform(g));
        } else if (op->which < 4) {
            number(GdipTranslateWorldTransform(g, (REAL)SHIFTS[op->x % 6], (REAL)SHIFTS[op->y % 6], (int)op->value % 2));
        } else {
            number(GdipScaleWorldTransform(g, (REAL)SIZES[op->x % 6], (REAL)SIZES[op->y % 6], (int)op->value % 2));
        }
    } else {
        number(op->which);
        if (op->which == 0 && op->value < 6) {
            number(GdipResetClip(g));
        } else if (op->which == 0) {
            number(GdipTranslateClip(g, (REAL)SHIFTS[op->x % 6], (REAL)SHIFTS[op->y % 6]));
        } else {
            number(GdipSetClipRectI(g, (int)op->x - 4, (int)op->y - 4, (int)op->w, (int)op->h, (int)op->value % 6));
        }
    }
}

static void all(void) {
    static const GETTER GET[6] = {GdipGetCompositingQuality, GdipGetInterpolationMode, GdipGetSmoothingMode, GdipGetTextRenderingHint, GdipGetPageUnit, get_contrast};
    DWORD at, which, i;
    for (at = 0; at < PLACES; at++) {
        GPOBJ g = graphics[at];
        DWORD sum = 2166136261u;
        put(" |");
        if (g != NULL) {
            int value = 0x55, x = 0x55, y = 0x55;
            REAL scale = 0x55;
            for (which = 0; which < 6; which++) {
                value = 0x55;
                if (GET[which](g, &value) != 0) {
                    put(" !");
                }
                number((DWORD)value);
            }
            GdipGetPageScale(g, &scale);
            number(*(DWORD *)&scale);
            GdipGetRenderingOrigin(g, &x, &y);
            number((DWORD)x);
            number((DWORD)y);
            for (which = 0; which < 2; which++) {
                REAL rect[4] = {0, 0, 0, 0};
                DWORD status = which == 0 ? GdipGetClipBounds(g, rect) : GdipGetVisibleClipBounds(g, rect);
                number(status);
                for (i = 0; i < 4; i++) {
                    number(*(DWORD *)&rect[i]);
                }
            }
        }
        for (i = 0; i < SIDE * SIDE; i++) {
            sum = (sum ^ pixels[at][i]) * 16777619u;
        }
        number(sum);
    }
    put("\r\n");
}

static void fresh(void) {
    DWORD at, i;
    for (at = 0; at < PLACES; at++) {
        for (i = 0; i < SIDE * SIDE; i++) {
            pixels[at][i] = 0;
        }
        GdipCreateBitmapFromScan0(SIDE, SIDE, SIDE * 4, 0x26200a, (PIXEL_BYTE *)pixels[at], &bitmaps[at]);
        GdipGetImageGraphicsContext(bitmaps[at], &graphics[at]);
    }
}

static void drop(void) {
    DWORD at;
    for (at = 0; at < PLACES; at++) {
        if (graphics[at] != NULL) {
            GdipDeleteGraphics(graphics[at]);
            graphics[at] = NULL;
        }
        GdipDisposeImage(bitmaps[at]);
    }
}

void entry(void) {
    DWORD token = gp_start();
    begin("gdiprandom");
    GdipCreateSolidFill(0xff3264c8u, &brush);
    play(8);
    GdiplusShutdown(token);
    finish("gdiprandom");
}
