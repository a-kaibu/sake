/*
 * GDI+ のテクスチャの筆 (GpTexture) の格子。
 *
 * 絵の並びと貸し出し、切り取る長方形 (REAL と INT)、塗り方の番号、行列の変え方、持つ絵 (GdipGetTextureImage) の大きさと画素、
 * 元の絵や筆の写しとの独立、NULL と正しくない引数を書く。種類の違う筆へ呼ぶと Windows は筆の外を読み書きして落ちるので、呼ばない。
 */
#include "gdiplus.h"
#include "gdipbmp.h"

IMPORT DWORD WINAPI GdipCreateTexture(GPOBJ image, int wrap, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateTexture2(GPOBJ image, int wrap, REAL x, REAL y, REAL width, REAL height, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateTexture2I(GPOBJ image, int wrap, int x, int y, int width, int height, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateTextureIA(GPOBJ image, const void *attributes, REAL x, REAL y, REAL width, REAL height, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateTextureIAI(GPOBJ image, const void *attributes, int x, int y, int width, int height, GPOBJ *made);
IMPORT DWORD WINAPI GdipGetTextureImage(GPOBJ brush, GPOBJ *image);
IMPORT DWORD WINAPI GdipGetTextureTransform(GPOBJ brush, GPOBJ matrix);
IMPORT DWORD WINAPI GdipSetTextureTransform(GPOBJ brush, GPOBJ matrix);
IMPORT DWORD WINAPI GdipResetTextureTransform(GPOBJ brush);
IMPORT DWORD WINAPI GdipMultiplyTextureTransform(GPOBJ brush, GPOBJ matrix, int order);
IMPORT DWORD WINAPI GdipTranslateTextureTransform(GPOBJ brush, REAL dx, REAL dy, int order);
IMPORT DWORD WINAPI GdipScaleTextureTransform(GPOBJ brush, REAL sx, REAL sy, int order);
IMPORT DWORD WINAPI GdipRotateTextureTransform(GPOBJ brush, REAL angle, int order);
IMPORT DWORD WINAPI GdipSetTextureWrapMode(GPOBJ brush, int wrap);
IMPORT DWORD WINAPI GdipGetTextureWrapMode(GPOBJ brush, int *wrap);
IMPORT DWORD WINAPI GdipCloneBrush(GPOBJ brush, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteBrush(GPOBJ brush);
IMPORT DWORD WINAPI GdipGetBrushType(GPOBJ brush, int *type);
IMPORT DWORD WINAPI GdipCreateMatrix2(REAL a, REAL b, REAL c, REAL d, REAL e, REAL f, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteMatrix(GPOBJ matrix);
IMPORT DWORD WINAPI GdipGetMatrixElements(GPOBJ matrix, REAL *elements);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *width);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *height);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);

static const int WRAPS[8] = {0, 1, 2, 3, 4, 5, -1, 0x7fffffff};
static GPOBJ probe_matrix;

static void say_matrix(GPOBJ brush) {
    REAL elements[6];
    DWORD i;
    for (i = 0; i < 6; i++) {
        elements[i] = UNSET;
    }
    say(" m");
    say_status(GdipGetTextureTransform(brush, probe_matrix));
    GdipGetMatrixElements(probe_matrix, elements);
    say_words(elements, 6);
}

/* 筆の持つ絵。 */
static void say_image(GPOBJ brush) {
    GPOBJ image = (GPOBJ)UNSET;
    DWORD words[3] = {UNSET, UNSET, UNSET};
    DWORD x, y;
    say(" i");
    say_status(GdipGetTextureImage(brush, &image));
    if (image == NULL || image == (GPOBJ)UNSET) {
        say(image == NULL ? " null" : " unset");
        return;
    }
    GdipGetImageWidth(image, words);
    GdipGetImageHeight(image, words + 1);
    GdipGetImagePixelFormat(image, words + 2);
    say_words(words, 3);
    for (y = 0; y < words[1] && y < 4; y++) {
        say(" /");
        for (x = 0; x < words[0] && x < 6; x++) {
            DWORD color = UNSET, status = GdipBitmapGetPixel(image, (int)x, (int)y, &color);
            if (status == 0) {
                say_words(&color, 1);
            } else {
                say(" ");
                say_status(status);
            }
        }
    }
    GdipDisposeImage(image);
}

static void say_brush(GPOBJ brush) {
    int value = (int)UNSET;
    say(" t");
    say_status(GdipGetBrushType(brush, &value));
    say_words((const DWORD *)&value, 1);
    value = (int)UNSET;
    say(" w");
    say_status(GdipGetTextureWrapMode(brush, &value));
    say_words((const DWORD *)&value, 1);
    say_matrix(brush);
    say_image(brush);
}

static void made(DWORD status, GPOBJ brush) {
    say("=");
    say_status(status);
    if (brush == NULL || brush == (GPOBJ)UNSET) {
        say(brush == NULL ? " null" : " unset");
    } else {
        say_brush(brush);
        GdipDeleteBrush(brush);
    }
    end_line();
}

/* 画素の決まった 5 × 3 の絵。 */
static GPOBJ picture(DWORD format) {
    GPOBJ image = new_bitmap(5, 3, format);
    DWORD i;
    for (i = 0; i < 15; i++) {
        GdipBitmapSetPixel(image, (int)(i % 5u), (int)(i / 5u), 0xf0000000u - i * 0x07000000u + i * 0x112005u);
    }
    return image;
}

static void formats(void) {
    DWORD i;
    for (i = 0; i < FORMATS; i++) {
        GPOBJ image = picture(FORMAT[i]), brush = (GPOBJ)UNSET;
        DWORD status = GdipCreateTexture(image, 1, &brush);
        say("format ");
        say_hex(FORMAT[i]);
        made(status, brush);
        brush = (GPOBJ)UNSET;
        status = GdipCreateTexture2I(image, 2, 1, 1, 3, 2, &brush);
        say("format_part ");
        say_hex(FORMAT[i]);
        made(status, brush);
        brush = (GPOBJ)UNSET;
        status = GdipCreateTextureIAI(image, NULL, 1, 1, 3, 2, &brush);
        say("format_ia ");
        say_hex(FORMAT[i]);
        made(status, brush);
        GdipDisposeImage(image);
    }
}

static void wraps(void) {
    GPOBJ image = picture(ARGB), brush;
    DWORD i, status;
    for (i = 0; i < 8; i++) {
        brush = (GPOBJ)UNSET;
        status = GdipCreateTexture(image, WRAPS[i], &brush);
        say("wrap ");
        say_hex((DWORD)WRAPS[i]);
        made(status, brush);
        brush = (GPOBJ)UNSET;
        status = GdipCreateTexture2(image, WRAPS[i], 0, 0, ONE, ONE, &brush);
        say("wrap2 ");
        say_hex((DWORD)WRAPS[i]);
        made(status, brush);
        brush = (GPOBJ)UNSET;
        status = GdipCreateTexture2I(image, WRAPS[i], 0, 0, 1, 1, &brush);
        say("wrap2i ");
        say_hex((DWORD)WRAPS[i]);
        made(status, brush);
    }
    GdipCreateTexture(image, 0, &brush);
    for (i = 0; i < 8; i++) {
        int value = (int)UNSET;
        say("set_wrap ");
        say_hex((DWORD)WRAPS[i]);
        say("=");
        say_status(GdipSetTextureWrapMode(brush, WRAPS[i]));
        GdipGetTextureWrapMode(brush, &value);
        say_words((const DWORD *)&value, 1);
        end_line();
    }
    GdipDeleteBrush(brush);
    GdipDisposeImage(image);
}

static void parts(void) {
    static const REAL RECTS[34][4] = {
        {0, 0, 0x40a00000, 0x40400000},                                 /* 全体 */
        {0, 0, 0x40c00000, 0x40400000},                                 /* 広い */
        {0, 0, 0x40a00000, 0x40800000},                                 /* 高い */
        {ONE, ONE, 0x40800000, 0x40000000},
        {ONE, ONE, 0x40a00000, 0x40000000},
        {0xbf800000, 0, 0x40000000, 0x40000000},                        /* 左の外 */
        {0, 0xbf800000, 0x40000000, 0x40000000},
        {0, 0, 0, ONE},                                                 /* 空 */
        {0, 0, ONE, 0},
        {0, 0, 0xbf800000, ONE},
        {0, 0, ONE, 0xbf800000},
        {0x3f000000, 0, 0x40000000, 0x40000000},                        /* 0.5 */
        {0, 0x3f000000, 0x40000000, 0x40000000},
        {0x3f000000, 0x3f000000, 0x40200000, 0x3fc00000},               /* 0.5 0.5 2.5 1.5 */
        {0x3ecccccd, 0x3f19999a, 0x4019999a, 0x3fb33333},               /* 0.4 0.6 2.4 1.4 */
        {0x3fc00000, 0x3fc00000, 0x40200000, 0x3f000000},               /* 1.5 1.5 2.5 0.5 */
        {0x40200000, 0x3f800000, 0x40200000, 0x3f800000},               /* 2.5 1 2.5 1 */
        {0, 0, 0x3f000000, 0x3f000000},
        {0, 0, 0x3ecccccd, ONE},
        {0, 0, 0x3f19999a, ONE},
        {0, 0, 0x40a66666, 0x40400000},                                 /* 5.2 */
        {0, 0, 0x40b33333, 0x40400000},                                 /* 5.6 */
        {0xbe99999a, 0, 0x40000000, 0x40000000},                        /* -0.3 */
        {0xbf000000, 0, 0x40000000, 0x40000000},                        /* -0.5 */
        {0xbf19999a, 0, 0x40000000, 0x40000000},                        /* -0.6 */
        {0x40800000, 0x40000000, ONE, ONE},                             /* 右下の一つ */
        {0x40a00000, 0, ONE, ONE},
        {0x40933333, 0, ONE, ONE},                                      /* 4.6 */
        {0x7fc00000, 0, ONE, ONE},                                      /* NaN */
        {0, 0, 0x7fc00000, ONE},
        {0, 0, 0x7f800000, ONE},                                        /* 無限大 */
        {0x4f000000, 0, ONE, ONE},                                      /* 2^31 */
        {0xcf000000, 0, 0x4f000000, ONE},
        {0x3fc00001, 0x3effffff, 0x3f800001, 0x3fffffff},
    };
    static const int WHOLE[12][4] = {
        {0, 0, 5, 3}, {0, 0, 6, 3}, {0, 0, 5, 4}, {1, 1, 4, 2}, {1, 1, 5, 2}, {-1, 0, 2, 2}, {0, 0, 0, 1}, {0, 0, 1, -1}, {4, 2, 1, 1},
        {2147483647, 0, 1, 1}, {2, 0, 2147483647, 1}, {2147483647, 0, 2147483647, 1},
    };
    GPOBJ image = picture(ARGB), brush;
    DWORD i, status;
    for (i = 0; i < 34; i++) {
        const REAL *r = RECTS[i];
        brush = (GPOBJ)UNSET;
        status = GdipCreateTexture2(image, 0, r[0], r[1], r[2], r[3], &brush);
        say("part");
        say_words(r, 4);
        made(status, brush);
        brush = (GPOBJ)UNSET;
        status = GdipCreateTextureIA(image, NULL, r[0], r[1], r[2], r[3], &brush);
        say("part_ia");
        say_words(r, 4);
        made(status, brush);
    }
    for (i = 0; i < 12; i++) {
        const int *r = WHOLE[i];
        brush = (GPOBJ)UNSET;
        status = GdipCreateTexture2I(image, 4, r[0], r[1], r[2], r[3], &brush);
        say("part_i");
        say_words((const DWORD *)r, 4);
        made(status, brush);
        brush = (GPOBJ)UNSET;
        status = GdipCreateTextureIAI(image, NULL, r[0], r[1], r[2], r[3], &brush);
        say("part_iai");
        say_words((const DWORD *)r, 4);
        made(status, brush);
    }
    GdipDisposeImage(image);
}

/* 絵の画素より大きい、32 ビットの色の写しが作れるか。 */
static void vast(void) {
    static PIXEL_BYTE given[64];
    GPOBJ image = NULL, brush = (GPOBJ)UNSET;
    DWORD status;
    GdipCreateBitmapFromScan0(0x2000000, 1, 4, 0x00030101, given, &image);
    say("vast.given");
    status = GdipCreateTexture(image, 0, &brush);
    made(status, brush);
    brush = (GPOBJ)UNSET;
    say("vast.part");
    status = GdipCreateTexture2I(image, 0, 3, 0, 2, 1, &brush);
    made(status, brush);
    GdipDisposeImage(image);
    image = new_bitmap(32768, 16384, 0x00030101);
    brush = (GPOBJ)UNSET;
    say("vast.own");
    status = GdipCreateTexture(image, 0, &brush);
    made(status, brush);
    GdipDisposeImage(image);
}

/* 元の絵・筆の写し・返した絵を変えても筆は変わらないか。 */
static void apart(DWORD step) {
    static PIXEL_BYTE given[64];
    GPOBJ image = NULL, brush = NULL, copy = NULL, taken = NULL;
    BITMAPDATA data = {0, 0, 0, 0, NULL, 0}, seen = {0, 0, 0, 0, NULL, 0};
    DWORD i, status;
    for (i = 0; i < sizeof given; i++) {
        given[i] = (PIXEL_BYTE)(i * 3 + 1);
    }
    GdipCreateBitmapFromScan0(4, 2, 16, ARGB, given, &image);
    say("apart ");
    say_dec(step);
    if (step == 5) {
        say(" lock");
        say_status(GdipBitmapLockBits(image, NULL, 3, ARGB, &data));
    }
    status = step == 6 ? GdipCreateTexture2I(image, 0, 0, 0, 4, 2, &brush) : GdipCreateTexture(image, 0, &brush);
    say(" ");
    say_status(status);
    if (brush == NULL) {
        say(" null");
        end_line();
        GdipDisposeImage(image);
        return;
    }
    if (step == 1 || step == 6) {
        given[0] = 0x99;
    }
    if (step == 2) {
        GdipBitmapSetPixel(image, 0, 0, 0x11223344);
    }
    if (step == 3) {
        GdipDisposeImage(image);
        image = NULL;
        given[1] = 0x77;
    }
    GdipGetTextureImage(brush, &taken);
    if (step == 4) {
        say_status(GdipBitmapSetPixel(taken, 0, 0, 0x55667788));
    }
    say_status(GdipBitmapLockBits(taken, NULL, 1, ARGB, &seen));
    say(seen.scan0 == given ? " given" : " other");
    say_status(GdipBitmapUnlockBits(taken, &seen));
    GdipDisposeImage(taken);
    say_image(brush);
    GdipSetTextureWrapMode(brush, 2);
    GdipCloneBrush(brush, &copy);
    GdipSetTextureWrapMode(brush, 3);
    GdipTranslateTextureTransform(brush, ONE, ONE, 0);
    GdipDeleteBrush(brush);
    say(" copy");
    say_brush(copy);
    GdipDeleteBrush(copy);
    end_line();
    if (step == 5) {
        say("unlock=");
        say_status(GdipBitmapUnlockBits(image, &data));
        end_line();
    }
    GdipDisposeImage(image);
}

static void turns(void) {
    static const REAL PAIRS[4][2] = {{ONE, 0x40000000}, {0xc0200000, 0x3f000000}, {0, 0x42340000}, {0x7fc00000, ONE}};
    static const int ORDERS[4] = {0, 1, 2, -1};
    GPOBJ image = picture(ARGB), brush = NULL, matrix = NULL, flat = NULL;
    DWORD i, j;
    GdipCreateTexture(image, 0, &brush);
    GdipCreateMatrix2(0x40000000, 0x3f000000, 0xbf000000, 0x40400000, 0x40a00000, 0xc0c00000, &matrix);
    GdipCreateMatrix2(ONE, ONE, ONE, ONE, 0, 0, &flat);
    for (i = 0; i < 4; i++) {
        for (j = 0; j < 4; j++) {
            say("turn ");
            say_hex((DWORD)ORDERS[i]);
            say_words(PAIRS[j], 2);
            say("=");
            say_status(GdipSetTextureTransform(brush, matrix));
            say_status(GdipTranslateTextureTransform(brush, PAIRS[j][0], PAIRS[j][1], ORDERS[i]));
            say_matrix(brush);
            say(" ");
            GdipSetTextureTransform(brush, matrix);
            say_status(GdipScaleTextureTransform(brush, PAIRS[j][0], PAIRS[j][1], ORDERS[i]));
            say_matrix(brush);
            say(" ");
            GdipSetTextureTransform(brush, matrix);
            say_status(GdipRotateTextureTransform(brush, PAIRS[j][1], ORDERS[i]));
            say_matrix(brush);
            say(" ");
            GdipResetTextureTransform(brush);
            GdipTranslateTextureTransform(brush, 0x41200000, 0x41a00000, 0);
            say_status(GdipMultiplyTextureTransform(brush, matrix, ORDERS[i]));
            say_matrix(brush);
            end_line();
        }
    }
    refused("set.flat", GdipSetTextureTransform(brush, flat));
    say_matrix(brush);
    end_line();
    refused("multiply.flat", GdipMultiplyTextureTransform(brush, flat, 0));
    say_matrix(brush);
    end_line();
    refused("scale.zero", GdipScaleTextureTransform(brush, 0, 0, 0));
    say_matrix(brush);
    end_line();
    refused("reset", GdipResetTextureTransform(brush));
    say_matrix(brush);
    end_line();
    refused("multiply.null", GdipMultiplyTextureTransform(brush, NULL, 0));
    refused("multiply.null_order", GdipMultiplyTextureTransform(brush, NULL, 7));
    refused("set.null", GdipSetTextureTransform(brush, NULL));
    refused("get.null_out", GdipGetTextureTransform(brush, NULL));
    refused("wrap.null_out", GdipGetTextureWrapMode(brush, NULL));
    refused("image.null_out", GdipGetTextureImage(brush, NULL));
    refused("null.get", GdipGetTextureTransform(NULL, probe_matrix));
    refused("null.set", GdipSetTextureTransform(NULL, matrix));
    refused("null.reset", GdipResetTextureTransform(NULL));
    refused("null.multiply", GdipMultiplyTextureTransform(NULL, matrix, 0));
    refused("null.multiply_null", GdipMultiplyTextureTransform(NULL, NULL, 0));
    refused("null.translate", GdipTranslateTextureTransform(NULL, 0, 0, 0));
    refused("null.scale", GdipScaleTextureTransform(NULL, ONE, ONE, 0));
    refused("null.rotate", GdipRotateTextureTransform(NULL, 0, 0));
    refused("null.wrap", GdipSetTextureWrapMode(NULL, 0));
    refused("null.wrap_wrong", GdipSetTextureWrapMode(NULL, 9));
    refused("null.get_wrap", GdipGetTextureWrapMode(NULL, (int *)&i));
    refused("null.image", GdipGetTextureImage(NULL, &matrix));
    GdipDeleteMatrix(flat);
    GdipDeleteBrush(brush);
    GdipDisposeImage(image);
}

static void refusals(const char *when, GPOBJ image) {
    GPOBJ brush = (GPOBJ)UNSET;
    DWORD status;
    say(when);
    say(".null_image");
    status = GdipCreateTexture(NULL, 0, &brush);
    made(status, brush);
    say(when);
    say(".null_image_wrap");
    status = GdipCreateTexture(NULL, 9, &brush);
    made(status, brush);
    refused("null_out", GdipCreateTexture(image, 0, NULL));
    say(when);
    say(".null_image2");
    brush = (GPOBJ)UNSET;
    status = GdipCreateTexture2(NULL, 0, 0, 0, ONE, ONE, &brush);
    made(status, brush);
    refused("null_out2", GdipCreateTexture2(image, 0, 0, 0, ONE, ONE, NULL));
    say(when);
    say(".null_image2i");
    brush = (GPOBJ)UNSET;
    status = GdipCreateTexture2I(NULL, 0, 0, 0, 1, 1, &brush);
    made(status, brush);
    refused("null_out2i", GdipCreateTexture2I(image, 0, 0, 0, 1, 1, NULL));
    say(when);
    say(".null_image_ia");
    brush = (GPOBJ)UNSET;
    status = GdipCreateTextureIA(NULL, NULL, 0, 0, ONE, ONE, &brush);
    made(status, brush);
    refused("null_out_ia", GdipCreateTextureIA(image, NULL, 0, 0, ONE, ONE, NULL));
    say(when);
    say(".null_image_iai");
    brush = (GPOBJ)UNSET;
    status = GdipCreateTextureIAI(NULL, NULL, 0, 0, 1, 1, &brush);
    made(status, brush);
    refused("null_out_iai", GdipCreateTextureIAI(image, NULL, 0, 0, 1, 1, NULL));
}

void entry(void) {
    DWORD token, i;
    GPOBJ image;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdiptex: start\r\n");
    SetLastError(MARK);
    refusals("stopped", NULL);
    token = gp_start();
    GdipCreateMatrix2(ONE, 0, 0, ONE, 0, 0, &probe_matrix);
    image = picture(ARGB);
    refusals("started", image);
    GdipDisposeImage(image);
    formats();
    wraps();
    parts();
    for (i = 0; i < 7; i++) {
        apart(i);
    }
    turns();
    vast();
    GdiplusShutdown(token);
    say("gdiptex: end\r\n");
    gp_flush();
    ExitProcess(42);
}
