/* GdipCreateTextureIA に絵の属性を渡した筆の塗り方と、写しの画素と並びと旗を測る。正解は Windows の出力 (guest/gdiptxia.golden)。 */
#include "gdiplus.h"
#include "gdipbmp.h"
#include "gdipres.h"
IMPORT DWORD WINAPI GdipCreateBitmapFromStream(void *stream, GPOBJ *image);
IMPORT void *WINAPI SHCreateMemStream(const void *data, DWORD size);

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

IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *flags);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, DWORD *size);
IMPORT DWORD WINAPI GdipGetImagePalette(GPOBJ image, void *palette, int size);
IMPORT DWORD WINAPI GdipCreateImageAttributes(GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImageAttributes(GPOBJ attributes);
IMPORT DWORD WINAPI GdipSetImageAttributesColorMatrix(GPOBJ attributes, int type, int enable, const DWORD *matrix, const DWORD *gray, int flags);
IMPORT DWORD WINAPI GdipSetImageAttributesColorKeys(GPOBJ attributes, int type, int enable, DWORD low, DWORD high);
IMPORT DWORD WINAPI GdipSetImageAttributesWrapMode(GPOBJ attributes, int wrap, DWORD color, int clamp);

/* 灰色にだけ掛ける行列 */
static const DWORD GRAY[25] = {0,0,0,0,0, 0,0,0,0,0, 0,0,0,0,0, 0,0,0,0x3f800000,0, 0x3f800000,0,0,0,0x3f800000};

/* 半分の不透明度と、赤と青の入れ替え。 */
static const DWORD MIXED[25] = {0,0,0x3f800000,0,0, 0,0x3f800000,0,0,0, 0x3f800000,0,0,0,0, 0,0,0,0x3f000000,0, 0,0x3e800000,0,0,0x3f800000};
static void loaded(const unsigned char *data, DWORD size, DWORD index) {
    GPOBJ a = NULL, b = NULL, image = NULL, brush, taken;
    DWORD i, flags, format;
    GdipCreateImageAttributes(&a);
    GdipCreateImageAttributes(&b);
    GdipSetImageAttributesColorMatrix(b, 0, 1, MIXED, NULL, 0);
    GdipCreateBitmapFromStream(SHCreateMemStream(data, size), &image);
    for (i = 0; i < 3; i++) {
        DWORD status;
        brush = (GPOBJ)UNSET;
        status = GdipCreateTextureIAI(image, i == 0 ? NULL : i == 1 ? a : b, 0, 0, 2, 2, &brush);
        say("loaded "); say_hex(index); say(" "); say_hex(i);
        if (status == 0) {
            taken = NULL; flags = UNSET; format = UNSET;
            GdipGetTextureImage(brush, &taken);
            GdipGetImageFlags(taken, &flags);
            GdipGetImagePixelFormat(taken, &format);
            say(" f "); say_hex(flags); say(" "); say_hex(format);
            GdipDisposeImage(taken);
        }
        made(status, brush);
    }
    GdipDisposeImage(image);
}

static void one(const char *name, DWORD index, DWORD format, GPOBJ attributes, int part) {
    GPOBJ image = picture(format), brush = (GPOBJ)UNSET;
    DWORD status;
    if (part) {
        status = GdipCreateTextureIAI(image, attributes, 1, 1, 3, 2, &brush);
    } else {
        status = GdipCreateTextureIAI(image, attributes, 0, 0, 5, 3, &brush);
    }
    say(name); say(" "); say_hex(index); say(" "); say_hex(format);
    if (status == 0) {
        GPOBJ taken = NULL;
        DWORD flags = UNSET, size = UNSET, palette[2 + 256], i;
        for (i = 0; i < 2 + 256; i++) palette[i] = UNSET;
        GdipGetTextureImage(brush, &taken);
        say(" f"); say_status(GdipGetImageFlags(taken, &flags)); say_words(&flags, 1);
        say(" p"); say_status(GdipGetImagePaletteSize(taken, &size)); say_words(&size, 1);
        if (size != UNSET && size <= sizeof palette && (format & 0x10000u)) {
            say_status(GdipGetImagePalette(taken, palette, (int)size));
            for (i = 0; i < 6 && i < size / 4u; i++) say_words(palette + i, 1);
        }
        GdipDisposeImage(taken);
    }
    made(status, brush);
    GdipDisposeImage(image);
}

void entry(void) {
    static const DWORD COLORS[4] = {0, 0xff102030, 0x80ffffff, 0x00ffffff};
    DWORD token, i, f;
    GPOBJ a;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdiptxia: start\r\n");
    token = gp_start();
    GdipCreateMatrix2(ONE, 0, 0, ONE, 0, 0, &probe_matrix);
    for (f = 0; f < FORMATS; f++) {
        one("null", 0, FORMAT[f], NULL, 0);
    }
    GdipCreateImageAttributes(&a);
    for (f = 0; f < FORMATS; f++) {
        one("empty", 0, FORMAT[f], a, 0);
    }
    for (i = 0; i < 6; i++) {
        GPOBJ b;
        GdipCreateImageAttributes(&b);
        say("set "); say_hex(i); say_status(GdipSetImageAttributesColorMatrix(b, (int)i, 1, MIXED, NULL, 0)); end_line();
        one("type", i, ARGB, b, 0);
        GdipDisposeImageAttributes(b);
    }
    GdipSetImageAttributesColorMatrix(a, 0, 1, MIXED, NULL, 0);
    for (f = 0; f < FORMATS; f++) {
        one("matrix", 0, FORMAT[f], a, 0);
    }
    one("matrix_part", 0, ARGB, a, 1);
    GdipSetImageAttributesColorMatrix(a, 2, 1, GRAY, NULL, 0);
    one("brush_over_default", 0, ARGB, a, 0);
    GdipSetImageAttributesColorMatrix(a, 2, 0, NULL, NULL, 0);
    one("brush_off", 0, ARGB, a, 0);
    GdipSetImageAttributesColorMatrix(a, 0, 0, NULL, NULL, 0);
    one("off", 0, ARGB, a, 0);
    GdipDisposeImageAttributes(a);
    GdipCreateImageAttributes(&a);
    say("key "); say_status(GdipSetImageAttributesColorKeys(a, 0, 1, 0x00000000, 0x00800000)); end_line();
    for (f = 0; f < FORMATS; f++) {
        one("key", 0, FORMAT[f], a, 0);
    }
    GdipSetImageAttributesColorMatrix(a, 0, 1, MIXED, NULL, 0);
    one("key_matrix", 0, ARGB, a, 0);
    GdipDisposeImageAttributes(a);
    for (i = 0; i < 5; i++) {
        for (f = 0; f < 4; f++) {
            DWORD clamp;
            for (clamp = 0; clamp < 2; clamp++) {
                GdipCreateImageAttributes(&a);
                say("wrapset "); say_hex(i); say(" "); say_hex(COLORS[f]); say(" "); say_hex(clamp); say(" ");
                say_status(GdipSetImageAttributesWrapMode(a, (int)i, COLORS[f], (int)clamp));
                end_line();
                one("wrapped", i * 8 + f * 2 + clamp, ARGB, a, 1);
                GdipDisposeImageAttributes(a);
            }
        }
    }
    for (i = 2; i < 5; i++) {
        GdipCreateImageAttributes(&a);
        GdipSetImageAttributesColorMatrix(a, (int)i, 1, MIXED, NULL, 0);
        for (f = 0; f < FORMATS; f++) {
            one("other", i, FORMAT[f], a, 0);
        }
        GdipSetImageAttributesColorMatrix(a, (int)i, 0, NULL, NULL, 0);
        one("other_off", i, ARGB, a, 0);
        GdipSetImageAttributesColorKeys(a, (int)i, 1, 0x00000000, 0x00800000);
        one("other_key", i, ARGB, a, 0);
        one("other_key_indexed", i, 0x00030803, a, 0);
        GdipSetImageAttributesColorKeys(a, (int)i, 0, 0, 0);
        one("other_key_off", i, ARGB, a, 0);
        GdipDisposeImageAttributes(a);
    }
    loaded(f4, sizeof f4, 4);
    loaded(f5, sizeof f5, 5);
    GdiplusShutdown(token);
    say("gdiptxia: end\r\n");
    gp_flush();
    ExitProcess(42);
}
