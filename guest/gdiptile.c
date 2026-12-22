/*
 * GDI+ の絵の筆での塗りの格子と、描く先の色の並びを一度 32 ビットへ直して塗る絵の、塗らない画素の格子。
 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdippaint.h"

IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipSetInterpolationMode(GPOBJ graphics, int mode);
IMPORT DWORD WINAPI GdipTranslateTextureTransform(GPOBJ brush, REAL x, REAL y, int order);

/* 絵の筆の敷き方と平行移動。 */
static void tiles(void) {
    static const REAL MOVE[4][2] = {
        {0, 0}, {ONE, 0x40000000}, {0xc0400000, 0xbf800000}, {0x42c80000, 0xc3480000},
    };
    int wrap, move, y, x, mode;
    for (wrap = 0; wrap <= 4; wrap++) {
        for (move = 0; move < 4; move++) {
            for (mode = 3; mode <= 4; mode++) {
                GPOBJ image = new_bitmap(3, 2, ARGB), brush = NULL;
                gp_seed = (DWORD)(wrap * 10 + move);
                for (y = 0; y < 2; y++) {
                    for (x = 0; x < 3; x++) {
                        GdipBitmapSetPixel(image, x, y, next_random() << 16 | next_random());
                    }
                }
                GdipCreateTexture(image, wrap, &brush);
                GdipDisposeImage(image);
                GdipTranslateTextureTransform(brush, MOVE[move][0], MOVE[move][1], 0);
                open_canvas(ARGB, 9, 6, 0);
                GdipSetSmoothingMode(painter, mode);
                /* 絵の筆は、描く先の原点では動かない。 */
                GdipSetRenderingOrigin(painter, 1, 1);
                say("tile ");
                say_dec((DWORD)wrap);
                say(" ");
                say_dec((DWORD)mode);
                say_words(MOVE[move], 2);
                say("=");
                say_status(GdipFillRectangleI(painter, brush, 0, 0, 9, 6));
                say_canvas(0, 1);
                close_canvas();
                GdipDeleteBrush(brush);
            }
        }
    }
}

/* 塗る長方形と、描く先の全体が書き直されるか。 */
static void rewrites(void) {
    static const int BOX[20][4] = {
        {1, 1, 2, 1}, {-3, 0, 2, 2}, {-2, 0, 2, 2}, {-1, 0, 1, 2}, {5, 0, 2, 2}, {4, 0, 2, 2}, {6, 0, 2, 2}, {0, -3, 2, 2},
        {0, -2, 2, 2}, {0, -1, 2, 1}, {0, 3, 2, 2}, {0, 2, 2, 2}, {0, 4, 2, 2}, {1, 1, 0, 1}, {1, 1, 1, -1}, {-9, -9, 30, 30},
        {1, 1, 1, 0}, {1, 1, 0, 0}, {2, 1, -1, 1}, {0, 0, 0x7fffffff, 1},
    };
    static const DWORD FORMS[7] = {0x00030101, 0x00030402, 0x00030803, 0x0010300c, 0x0034400d, 0x001c400e, 0x00021005};
    static const DWORD COLOR[2] = {0xff204080, 0x00000000};
    int f, b, c, mode;
    for (f = 0; f < 7; f++) {
        for (b = 0; b < 20; b++) {
            for (c = 0; c < 2; c++) {
                for (mode = 3; mode <= 4; mode++) {
                    GPOBJ brush = solid(COLOR[c]);
                    gp_seed = (DWORD)(f * 50 + b);
                    open_canvas(FORMS[f], 5, 3, 0xff);
                    GdipSetSmoothingMode(painter, mode);
                    say("rewrite");
                    say_words(&FORMS[f], 1);
                    say(" ");
                    say_dec((DWORD)b);
                    say(" ");
                    say_dec((DWORD)c);
                    say(" ");
                    say_dec((DWORD)mode);
                    say("=");
                    say_status(GdipFillRectangleI(painter, brush, BOX[b][0], BOX[b][1], BOX[b][2], BOX[b][3]));
                    say_canvas(0, 1);
                    close_canvas();
                    GdipDeleteBrush(brush);
                }
            }
        }
    }
}

/* 小さい絵の中を、縁を滑らかにして、半画素ずらして塗る。塗る画素が一つも無い場合を含む。 */
static void slivers(void) {
    static const DWORD FORMS[2] = {0x00030803, 0x0034400d};
    static const REAL BOX[8][4] = {
        {0xbf000000, 0, 0x3d000000, ONE}, {0x3f700000, 0, 0x3d800000, ONE}, {0x3f700000, 0, 0x3c800000, ONE}, {0, 0x3f600000, ONE, 0x3d000000},
        {0x40900000, 0, ONE, ONE}, {0x40980000, 0, ONE, ONE}, {0xbf800000, 0, 0x3f000000, ONE}, {0xbf800000, 0, 0x3f200000, ONE},
    };
    int f, b, mode;
    for (f = 0; f < 2; f++) {
        for (b = 0; b < 8; b++) {
            for (mode = 3; mode <= 5; mode++) {
                GPOBJ brush = solid(0xff204080);
                gp_seed = (DWORD)(f * 50 + b);
                open_canvas(FORMS[f], 5, 2, 0xff);
                GdipSetSmoothingMode(painter, mode);
                say("sliver ");
                say_dec((DWORD)f);
                say(" ");
                say_dec((DWORD)b);
                say(" ");
                say_dec((DWORD)mode);
                say("=");
                say_status(GdipFillRectangle(painter, brush, BOX[b][0], BOX[b][1], BOX[b][2], BOX[b][3]));
                say_canvas(0, 1);
                close_canvas();
                GdipDeleteBrush(brush);
            }
        }
    }
}

/* 描く先の色の表を替えた絵。 */
static void palettes(void) {
    static const DWORD FORMS[3] = {0x00030101, 0x00030402, 0x00030803};
    static DWORD palette[2 + 256];
    int f, q, i, count;
    for (f = 0; f < 3; f++) {
        for (count = 1; count <= 256; count *= 2) {
            if (count > 1 << (FORMS[f] >> 8 & 0xffu)) {
                break;
            }
            for (q = 0; q <= 2; q += 2) {
                GPOBJ brush = solid(0x80c04020);
                gp_seed = (DWORD)(f * 50 + count);
                palette[0] = 0;
                palette[1] = (DWORD)count;
                for (i = 0; i < count; i++) {
                    palette[2 + i] = next_random() << 16 | next_random();
                }
                open_canvas(FORMS[f], 9, 3, 0xff);
                GdipSetImagePalette(canvas, palette);
                GdipSetCompositingQuality(painter, q);
                say("palette ");
                say_dec((DWORD)f);
                say(" ");
                say_dec((DWORD)count);
                say(" ");
                say_dec((DWORD)q);
                say("=");
                say_status(GdipFillRectangleI(painter, brush, 2, 1, 5, 2));
                say_canvas(0, 1);
                close_canvas();
                GdipDeleteBrush(brush);
            }
        }
    }
}

/* 画素を分け合う絵の片方へ描く。 */
static void shared(void) {
    GPOBJ image = new_bitmap(3, 1, ARGB), twin = NULL, brush = solid(0xff204080);
    DWORD color = 0;
    GdipBitmapSetPixel(image, 0, 0, 0xffabcdef);
    GdipCloneImage(image, &twin);
    GdipGetImageGraphicsContext(image, &painter);
    refused("shared", GdipFillRectangleI(painter, brush, 0, 0, 2, 1));
    refused("shared_image", GdipBitmapGetPixel(image, 0, 0, &color));
    say("shared_image_color=");
    say_hex(color);
    end_line();
    refused("shared_twin", GdipBitmapGetPixel(twin, 0, 0, &color));
    say("shared_twin_color=");
    say_hex(color);
    end_line();
    GdipDeleteGraphics(painter);
    GdipDisposeImage(image);
    GdipDisposeImage(twin);
    GdipDeleteBrush(brush);
}

/* 補間の仕方を替えたときの、整数だけ動かした絵の筆。 */
static void interpolations(void) {
    int mode, move;
    for (mode = 3; mode <= 7; mode++) {
        for (move = 0; move < 2; move++) {
            GPOBJ image = new_bitmap(3, 2, ARGB), brush = NULL;
            int x;
            gp_seed = 77;
            for (x = 0; x < 6; x++) {
                GdipBitmapSetPixel(image, x % 3, x / 3, next_random() << 16 | next_random());
            }
            GdipCreateTexture(image, 1, &brush);
            GdipDisposeImage(image);
            GdipTranslateTextureTransform(brush, move == 0 ? 0 : 0xc0a00000, 0, 0);
            open_canvas(ARGB, 8, 2, 0);
            GdipSetInterpolationMode(painter, mode);
            say("interpolate ");
            say_dec((DWORD)mode);
            say(" ");
            say_dec((DWORD)move);
            say("=");
            say_status(GdipFillRectangleI(painter, brush, 0, 0, 8, 2));
            say_canvas(0, 1);
            close_canvas();
            GdipDeleteBrush(brush);
        }
    }
}

/* 不透明度より大きい色の値を持つ、不透明度を掛けた色の絵の筆。 */
static void overflowing(void) {
    static PIXEL_BYTE cells[96];
    int f, q, i;
    for (f = 0; f < PAINTS; f++) {
        for (q = 0; q <= 2; q += 2) {
            GPOBJ image = NULL, brush = NULL;
            gp_seed = (DWORD)(f * 10 + 3);
            for (i = 0; i < 96; i++) {
                cells[i] = (PIXEL_BYTE)next_random();
                if ((i & 3) == 3 && next_random() % 3u == 0) {
                    cells[i] = (PIXEL_BYTE)((next_random() & 1u) * 255u);
                }
            }
            /* 一つおきの列は、全て 0 か、その値のまま。 */
            for (i = 0; i < 96; i += 8) {
                if (next_random() & 1u) {
                    cells[i] = cells[i + 1] = cells[i + 2] = cells[i + 3] = 0;
                }
            }
            GdipCreateBitmapFromScan0(12, 2, 48, PARGB, cells, &image);
            GdipCreateTexture(image, 0, &brush);
            open_canvas(PAINT[f], 12, 2, 0xff);
            GdipSetCompositingQuality(painter, q);
            say("overflow ");
            say_dec((DWORD)f);
            say(" ");
            say_dec((DWORD)q);
            say("=");
            say_status(GdipFillRectangleI(painter, brush, 0, 0, 12, 2));
            say_canvas(0, 1);
            close_canvas();
            GdipDisposeImage(image);
            GdipDeleteBrush(brush);
        }
    }
}

/* 縁を滑らかにすると端の画素が透明になる、薄い色。 */
static void faint(void) {
    static const DWORD COLOR[4] = {0x02ffffff, 0x04ff8000, 0x08102030, 0x14e0c0a0};
    static const DWORD FORMS[2] = {0x00021005, 0x00021006};
    int f, c, q, x;
    for (f = 0; f < 2; f++) {
        for (c = 0; c < 4; c++) {
            for (q = 0; q <= 2; q += 2) {
                for (x = 0; x < 4; x++) {
                    GPOBJ brush = solid(COLOR[c]);
                    gp_seed = (DWORD)(f * 100 + c * 10 + x);
                    open_canvas(FORMS[f], 12, 2, 0xff);
                    GdipSetCompositingQuality(painter, q);
                    GdipSetSmoothingMode(painter, 4);
                    say("faint ");
                    say_dec((DWORD)f);
                    say(" ");
                    say_dec((DWORD)c);
                    say(" ");
                    say_dec((DWORD)q);
                    say(" ");
                    say_dec((DWORD)x);
                    say("=");
                    /* 左は x + 0.4375、幅は 5.125、上は 0.25、高さは 1.5。 */
                    say_status(GdipFillRectangle(painter, brush, (REAL[4]){0x3ee00000, 0x3fb80000, 0x401c0000, 0x405c0000}[x], 0x3e800000, 0x40a40000, 0x3fc00000));
                    say_canvas(0, 1);
                    close_canvas();
                    GdipDeleteBrush(brush);
                }
            }
        }
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    token = gp_start();
    tiles();
    rewrites();
    slivers();
    interpolations();
    overflowing();
    faint();
    palettes();
    shared();
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
