/*
 * GDI+ の絵 (GpBitmap) を画素と DIB から作る関数、写し、切り出し、回転、パレット、解像度と、絵の値を読む関数。
 * 値は整数か REAL のビット列。番地は出さない。
 */
#include "gdiplus.h"

int _fltused = 1;

static inline float as_float(REAL bits) {
    union {
        REAL bits;
        float value;
    } both;
    both.bits = bits;
    return both.value;
}

IMPORT DWORD WINAPI GdipCreateBitmapFromScan0(int width, int height, int stride, DWORD format, unsigned char *scan0, GPOBJ *made);
IMPORT DWORD WINAPI GdipCreateBitmapFromGdiDib(const void *info, void *bits, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneImage(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneBitmapArea(float x, float y, float width, float height, DWORD format, GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipCloneBitmapAreaI(int x, int y, int width, int height, DWORD format, GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDisposeImage(GPOBJ image);
IMPORT DWORD WINAPI GdipGetImageBounds(GPOBJ image, REAL *rect, int *unit);
IMPORT DWORD WINAPI GdipGetImageDimension(GPOBJ image, REAL *width, REAL *height);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *flags);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *height);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *width);
IMPORT DWORD WINAPI GdipGetImageHorizontalResolution(GPOBJ image, REAL *dpi);
IMPORT DWORD WINAPI GdipGetImageVerticalResolution(GPOBJ image, REAL *dpi);
IMPORT DWORD WINAPI GdipBitmapSetResolution(GPOBJ image, float across, float down);
IMPORT DWORD WINAPI GdipGetImageRawFormat(GPOBJ image, DWORD *guid);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageType(GPOBJ image, DWORD *type);
IMPORT DWORD WINAPI GdipGetImagePalette(GPOBJ image, DWORD *palette, int size);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, int *size);
IMPORT DWORD WINAPI GdipSetImagePalette(GPOBJ image, const DWORD *palette);
IMPORT DWORD WINAPI GdipGetPropertyCount(GPOBJ image, DWORD *count);
IMPORT DWORD WINAPI GdipGetPropertyIdList(GPOBJ image, DWORD count, DWORD *ids);
IMPORT DWORD WINAPI GdipImageGetFrameDimensionsCount(GPOBJ image, DWORD *count);
IMPORT DWORD WINAPI GdipImageGetFrameDimensionsList(GPOBJ image, DWORD *guids, DWORD count);
IMPORT DWORD WINAPI GdipImageGetFrameCount(GPOBJ image, const DWORD *guid, DWORD *count);
IMPORT DWORD WINAPI GdipImageSelectActiveFrame(GPOBJ image, const DWORD *guid, DWORD index);
IMPORT DWORD WINAPI GdipImageRotateFlip(GPOBJ image, int type);
IMPORT DWORD WINAPI GdipBitmapGetPixel(GPOBJ image, int x, int y, DWORD *color);
IMPORT DWORD WINAPI GdipBitmapSetPixel(GPOBJ image, int x, int y, DWORD color);
IMPORT DWORD WINAPI GdipGetImageGraphicsContext(GPOBJ image, GPOBJ *made);
IMPORT DWORD WINAPI GdipDeleteGraphics(GPOBJ graphics);

static void status(const char *name, DWORD st) {
    say(name);
    say("=");
    say_status(st);
    end_line();
}

static void word(DWORD v) {
    say(" ");
    say_hex(v);
}

static void made(const char *name, DWORD st, const GPOBJ *got) {
    say(name);
    say("=");
    say_status(st);
    say(*got == (GPOBJ)UNSET ? " unset" : *got == NULL ? " null" : " made");
    end_line();
}

/* 絵の値と、中の画素と外の一つ。 */
static void show(const char *name, GPOBJ image) {
    REAL rect[4] = {UNSET, UNSET, UNSET, UNSET}, w = UNSET, h = UNSET, dpi[2] = {UNSET, UNSET};
    int unit = 0x55, size = 0x55;
    DWORD flags = 0x55, height = 0x55, width = 0x55, format = 0x55, type = 0x55, guid[4] = {0x55, 0x55, 0x55, 0x55};
    DWORD count = 0x55, x, y;
    say(name);
    say(" ");
    say_status(GdipGetImageBounds(image, rect, &unit));
    say_words(rect, 4);
    word((DWORD)unit);
    say(" ");
    say_status(GdipGetImageDimension(image, &w, &h));
    word(w);
    word(h);
    say(" ");
    say_status(GdipGetImageFlags(image, &flags));
    word(flags);
    say(" ");
    say_status(GdipGetImageHeight(image, &height));
    say_status(GdipGetImageWidth(image, &width));
    word(height);
    word(width);
    say(" ");
    say_status(GdipGetImageHorizontalResolution(image, &dpi[0]));
    say_status(GdipGetImageVerticalResolution(image, &dpi[1]));
    say_words(dpi, 2);
    say(" ");
    say_status(GdipGetImagePixelFormat(image, &format));
    word(format);
    say(" ");
    say_status(GdipGetImageType(image, &type));
    word(type);
    say(" ");
    say_status(GdipGetImageRawFormat(image, guid));
    say_words(guid, 4);
    say(" ");
    say_status(GdipGetImagePaletteSize(image, &size));
    word((DWORD)size);
    say(" ");
    say_status(GdipGetPropertyCount(image, &count));
    word(count);
    end_line();
    for (y = 0; y < 3; y++) {
        say(" row");
        for (x = 0; x < 3; x++) {
            DWORD color = UNSET;
            DWORD st = GdipBitmapGetPixel(image, (int)x, (int)y, &color);
            say_status(st);
            /* 外の画素を読むと、本物が色に書く値は呼ぶたびに決まらない。 */
            if (!st) word(color);
        }
        end_line();
    }
    gp_flush();
}

static void resolution_of(GPOBJ image) {
    REAL dpi[2] = {UNSET, UNSET};
    GdipGetImageHorizontalResolution(image, &dpi[0]);
    GdipGetImageVerticalResolution(image, &dpi[1]);
    say_words(dpi, 2);
}

/* 90 度回す前と後の解像度。 */
static void turned(const char *name, GPOBJ image) {
    say(name);
    resolution_of(image);
    say(" ");
    say_status(GdipImageRotateFlip(image, 1));
    resolution_of(image);
    end_line();
    GdipDisposeImage(image);
    gp_flush();
}

static unsigned char pixels[64] = {
    1, 2, 3, 255, 4, 5, 6, 128, 7, 8, 9, 0, 10, 11, 12, 255,
    13, 14, 15, 64, 16, 17, 18, 255, 19, 20, 21, 255, 22, 23, 24, 200,
    25, 26, 27, 255, 28, 29, 30, 255, 31, 32, 33, 255, 34, 35, 36, 255,
    37, 38, 39, 255, 40, 41, 42, 255, 43, 44, 45, 255, 46, 47, 48, 255,
};

static const DWORD FRAME_TIME[4] = {0x6aedbd6d, 0x42d53fb4, 0x4d83e0b5, 0x6a4d54a3};
static const DWORD FRAME_PAGE[4] = {0x7462dc86, 0x4c7e6180, 0xb33b3f8e, 0x92eba3ee};

static void frames(GPOBJ image) {
    DWORD count = 0x55, guids[4] = {0x55, 0x55, 0x55, 0x55}, ids[2] = {0x55, 0x55};
    status("dimensions", GdipImageGetFrameDimensionsCount(image, &count));
    word(count);
    end_line();
    status("list", GdipImageGetFrameDimensionsList(image, guids, 1));
    say_words(guids, 4);
    end_line();
    count = 0x55;
    status("count-null", GdipImageGetFrameCount(NULL, FRAME_TIME, &count));
    word(count);
    end_line();
    status("select-null", GdipImageSelectActiveFrame(NULL, FRAME_PAGE, 0));
    status("ids", GdipGetPropertyIdList(image, 0, ids));
}

/* 回したときの解像度を、作り方ごとに。 */
static void rotations(void) {
    static const struct {
        const char *name;
        DWORD from;
        int area;
        DWORD to;
    } CASES[] = {
        {"turn-scan0", 0x26200a, 0, 0},         {"turn-clone", 0x26200a, 1, 0},
        {"turn-area-same", 0x26200a, 2, 0x26200a}, {"turn-area-rgb", 0x26200a, 2, 0x22009},
        {"turn-whole-rgb", 0x26200a, 3, 0x22009},  {"turn-whole-same", 0x26200a, 3, 0x26200a},
    };
    unsigned i;
    for (i = 0; i < sizeof CASES / sizeof CASES[0]; i++) {
        GPOBJ image = 0, got = 0;
        GdipCreateBitmapFromScan0(3, 3, 16, CASES[i].from, pixels, &image);
        GdipBitmapSetResolution(image, 100.0f, 150.0f);
        if (CASES[i].area == 0) {
            turned(CASES[i].name, image);
            continue;
        }
        if (CASES[i].area == 1) GdipCloneImage(image, &got);
        if (CASES[i].area == 2) GdipCloneBitmapAreaI(1, 0, 2, 3, CASES[i].to, image, &got);
        if (CASES[i].area == 3) GdipCloneBitmapAreaI(0, 0, 3, 3, CASES[i].to, image, &got);
        turned(CASES[i].name, got);
        GdipDisposeImage(image);
    }
    {
        GPOBJ image = 0, got = 0;
        DWORD color;
        GdipCreateBitmapFromScan0(3, 3, 16, 0x26200a, pixels, &image);
        GdipBitmapSetResolution(image, 100.0f, 150.0f);
        GdipCloneBitmapAreaI(1, 0, 2, 3, 0x22009, image, &got);
        GdipBitmapGetPixel(got, 0, 0, &color);
        turned("turn-area-read", got);
        got = 0;
        GdipCloneBitmapAreaI(1, 0, 2, 3, 0x22009, image, &got);
        GdipBitmapSetResolution(got, 120.0f, 180.0f);
        turned("turn-area-set", got);
        /* 形式を直した写しから作る絵と、回し方と、書いた後。 */
        for (i = 0; i < 3; i++) {
            static const char *const NAMES[3] = {"turn-rgb-clone", "turn-rgb-written", "turn-rgb-half"};
            GPOBJ next = 0;
            got = 0;
            GdipCloneBitmapAreaI(0, 0, 3, 3, 0x22009, image, &got);
            if (i == 0) GdipCloneImage(got, &next);
            if (i == 1) GdipBitmapSetPixel(got, 0, 0, 0xff010203);
            if (i == 2) {
                say(NAMES[i]);
                say(" ");
                say_status(GdipImageRotateFlip(got, 2));
                resolution_of(got);
                end_line();
            }
            if (next) {
                turned(NAMES[i], next);
                GdipDisposeImage(got);
            } else if (i == 1) {
                turned(NAMES[i], got);
            } else {
                GdipDisposeImage(got);
            }
        }
        GdipDisposeImage(image);
    }
}

static void palettes(void) {
    GPOBJ image = 0;
    DWORD palette[6] = {0, 2, 0xff102030, 0x80405060, 0x55, 0x55};
    DWORD got[260];
    DWORD i;
    int size = 0;
    made("indexed", GdipCreateBitmapFromScan0(3, 3, 0, 0x00030803, NULL, &image), &image);
    show("indexed", image);
    status("set-palette", GdipSetImagePalette(image, palette));
    GdipGetImagePaletteSize(image, &size);
    for (i = 0; i < 260; i++) got[i] = 0x55555555u;
    status("get-palette", GdipGetImagePalette(image, got, size));
    word((DWORD)size);
    say_words(got, 6);
    end_line();
    status("get-palette-short", GdipGetImagePalette(image, got, size - 1));
    status("set-null", GdipSetImagePalette(image, NULL));
    GdipDisposeImage(image);
}

void entry(void) {
    DWORD token = gp_start();
    GPOBJ image = 0, other = (GPOBJ)UNSET, graphics = (GPOBJ)UNSET;
    static struct {
        DWORD size;
        int width, height;
        unsigned short planes, bits;
        DWORD compression, image_size;
        int across, down;
        DWORD used, important;
        DWORD colors[4];
    } info = {40, 3, -3, 1, 32, 0, 0, 3780, 3780, 0, 0, {0, 0, 0, 0}};
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    made("scan0", GdipCreateBitmapFromScan0(3, 3, 16, 0x26200a, pixels, &image), &image);
    show("scan0", image);
    frames(image);
    status("resolution", GdipBitmapSetResolution(image, as_float(0x42c80000u), as_float(0x43160001u)));
    status("resolution-zero", GdipBitmapSetResolution(image, 0.0f, 96.0f));
    status("set-pixel", GdipBitmapSetPixel(image, 1, 1, 0xff445566));
    show("changed", image);

    made("clone", GdipCloneImage(image, &other), &other);
    show("clone", other);
    GdipDisposeImage(other);
    other = (GPOBJ)UNSET;
    made("area", GdipCloneBitmapArea(as_float(0x3f99999au), as_float(0x3f000000u), as_float(0x3fd9999au), 2.0f, 0x26200a, image, &other), &other);
    show("area", other);
    GdipDisposeImage(other);
    other = (GPOBJ)UNSET;
    made("area-i", GdipCloneBitmapAreaI(1, 0, 2, 3, 0x22009, image, &other), &other);
    show("area-i", other);
    status("rotate", GdipImageRotateFlip(other, 1));
    show("rotated", other);
    GdipDisposeImage(other);
    other = (GPOBJ)UNSET;
    made("area-outside", GdipCloneBitmapAreaI(2, 2, 5, 5, 0x26200a, image, &other), &other);
    status("area-null", GdipCloneBitmapAreaI(0, 0, 1, 1, 0x26200a, image, NULL));
    status("clone-null", GdipCloneImage(image, NULL));

    made("graphics", GdipGetImageGraphicsContext(image, &graphics), &graphics);
    GdipDeleteGraphics(graphics);
    GdipDisposeImage(image);

    image = 0;
    made("dib", GdipCreateBitmapFromGdiDib(&info, pixels, &image), &image);
    show("dib", image);
    GdipDisposeImage(image);
    other = (GPOBJ)UNSET;
    made("dib-null", GdipCreateBitmapFromGdiDib(NULL, pixels, &other), &other);

    other = (GPOBJ)UNSET;
    made("bad-size", GdipCreateBitmapFromScan0(0, 3, 0, 0x26200a, NULL, &other), &other);
    other = (GPOBJ)UNSET;
    made("bad-format", GdipCreateBitmapFromScan0(3, 3, 0, 7, NULL, &other), &other);
    status("scan0-null-out", GdipCreateBitmapFromScan0(3, 3, 0, 0x26200a, NULL, NULL));
    palettes();
    rotations();
    {
        static const int PELS[][2] = {{0, 0}, {3780, 0}, {0, 3780}, {2000, 5000}, {1, 1}, {-1, -1}};
        unsigned i;
        for (i = 0; i < sizeof PELS / sizeof PELS[0]; i++) {
            DWORD flags = 0x55;
            info.across = PELS[i][0];
            info.down = PELS[i][1];
            image = 0;
            GdipCreateBitmapFromGdiDib(&info, pixels, &image);
            say("dib-pels");
            say_status(GdipGetImageFlags(image, &flags));
            word(flags);
            resolution_of(image);
            end_line();
            GdipDisposeImage(image);
        }
    }
    status("dispose-null", GdipDisposeImage(NULL));
    GdiplusShutdown(token);
    gp_flush();
    ExitProcess(42);
}
