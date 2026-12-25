/*
 * GDI+ の長方形の塗りの端の格子。
 *
 * 長方形の位置と大きさ、長さの単位と倍率、縁の滑らかさごとに、塗った後の不透明度を書く。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdippaint.h"

static void edge(const REAL *rect, int mode, int unit, REAL scale) {
    GPOBJ brush = solid(0xffffffff);
    open_canvas(ARGB, 8, 6, 0);
    GdipSetSmoothingMode(painter, mode);
    GdipSetPageUnit(painter, unit);
    GdipSetPageScale(painter, scale);
    say("edge");
    say_words(rect, 4);
    say(" ");
    say_dec((DWORD)mode);
    say(" ");
    say_dec((DWORD)unit);
    say_words(&scale, 1);
    say("=");
    say_status(GdipFillRectangle(painter, brush, rect[0], rect[1], rect[2], rect[3]));
    say_canvas(3, 4);
    close_canvas();
    GdipDeleteBrush(brush);
}

/* 長方形の端。 */
static void edges(void) {
    static const REAL AT[12] = {
        0x3f800000, 0x3f800001, 0x3f802000, 0x3f804000, 0x3f806000, 0x3f810000, 0x3f880000, 0x3fc00000, 0x3fff0000, 0x3fffff00, 0xbf000000, 0x3eaaaaab,
    };
    static const REAL SIZE[9] = {
        0x40000000, 0x3f800000, 0x3f000000, 0x3d800000, 0x38000000, 0x00000000, 0x80000000, 0xbf800000, 0x40400001,
    };
    static const REAL ODD[7] = {0x7fc00000, 0x7f800000, 0xff800000, 0x4f000000, 0xcf000000, 0x4b000000, 0x7f000000};
    static const REAL SCALES[4] = {0x3f800000, 0x3f000000, 0x3fc00000, 0x3dcccccd};
    int i, j, mode, unit;
    REAL rect[4];
    for (mode = 3; mode <= 5; mode++) {
        for (i = 0; i < 12; i++) {
            for (j = 0; j < 9; j++) {
                rect[0] = AT[i];
                rect[1] = AT[(i * 5 + j) % 12];
                rect[2] = SIZE[j];
                rect[3] = SIZE[(j * 2 + i) % 5];
                edge(rect, mode, 2, ONE);
            }
        }
        for (i = 0; i < 40; i++) {
            for (j = 0; j < 4; j++) {
                rect[j] = random_real(125, 129) & 0x7fffffff;
            }
            edge(rect, mode, 2, ONE);
        }
        for (i = 0; i < 7; i++) {
            for (j = 0; j < 4; j++) {
                rect[0] = rect[1] = 0;
                rect[2] = rect[3] = 0x40400000;
                rect[j] = ODD[i];
                edge(rect, mode, 2, ONE);
            }
        }
        for (unit = 0; unit <= 6; unit++) {
            if (unit == 1) {
                continue;
            }
            for (i = 0; i < 4; i++) {
                rect[0] = 0x3f333333;
                rect[1] = 0x3e99999a;
                rect[2] = 0x3fd9999a;
                rect[3] = 0x3f8ccccd;
                edge(rect, mode, unit, SCALES[i]);
            }
        }
    }
}

/* 答えが ValueOverflow に替わる大きさ。 */
static void limits(void) {
    static const REAL AT[8] = {0, ONE, 0x40e00000, 0x41200000, 0xc0400000, 0xc1200000, 0xca000000, 0xcc800000};
    /* 絵の右端 (幅 8) と下の端 (高さ 6) の近く。 */
    static const REAL NEAR[2][7] = {
        {0x40e00000, 0x40ecccd0, 0x40f00000, 0x40f80000, 0x41000000, 0x41080000, 0x41100000},
        {0x40a00000, 0x40acccd0, 0x40b00000, 0x40b80000, 0x40c00000, 0x40d00000, 0x40e00000},
    };
    int mode, power, less, side, i;
    REAL rect[4];
    for (mode = 3; mode <= 5; mode++) {
        for (side = 0; side < 2; side++) {
            for (i = 0; i < 7; i++) {
                rect[1 - side] = 0;
                rect[3 - side] = 0x40400000;
                rect[side] = NEAR[side][i];
                rect[2 + side] = 0x4c000000;
                edge(rect, mode, 2, ONE);
            }
        }
    }
    for (mode = 3; mode <= 4; mode++) {
        for (power = 22; power <= 32; power++) {
            for (less = -1; less <= 1; less++) {
                REAL big = (REAL)((power + 127) << 23) + (DWORD)less;
                for (side = 0; side < 2; side++) {
                    rect[1 - side] = 0;
                    rect[3 - side] = 0x40400000;
                    rect[side] = big;
                    rect[2 + side] = 0x40400000;
                    edge(rect, mode, 2, ONE);
                    rect[side] = big | 0x80000000;
                    edge(rect, mode, 2, ONE);
                    rect[2 + side] = big;
                    edge(rect, mode, 2, ONE);
                    rect[2 + side] = big + 0x00800000;
                    edge(rect, mode, 2, ONE);
                    for (i = 0; i < 8; i++) {
                        if (side == 0 || i == 0) {
                            rect[side] = AT[i];
                            rect[2 + side] = big;
                            edge(rect, mode, 2, ONE);
                        }
                    }
                }
            }
        }
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    token = gp_start();
    edges();
    limits();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
