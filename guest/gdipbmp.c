/*
 * GDI+ の絵 (GpBitmap) を作る関数、大きさ・色の並び・印・パレットを読む関数、一つの画素を読み書きする関数、写しと消去の格子。
 *
 * 確保したメモリの番地は書かず、呼び元の画素を使っているかだけを書く。
 */
#include "gdiplus.h"
#include "gdipbmp.h"

IMPORT DWORD WINAPI GdipGetImageDimension(GPOBJ image, REAL *width, REAL *height);
IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *flags);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *height);
IMPORT DWORD WINAPI GdipGetImageWidth(GPOBJ image, DWORD *width);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, int *size);
IMPORT DWORD WINAPI GdipGetImagePixelFormat(GPOBJ image, DWORD *format);
IMPORT DWORD WINAPI GdipGetImageType(GPOBJ image, DWORD *type);

static PIXEL_BYTE given[4096];
static DWORD colors[260];

static void create(int width, int height, int stride, DWORD format, PIXEL_BYTE *scan0) {
    GPOBJ made = (GPOBJ)UNSET;
    DWORD status = GdipCreateBitmapFromScan0(width, height, stride, format, scan0, &made);
    say("create ");
    say_hex((DWORD)width);
    say(" ");
    say_hex((DWORD)height);
    say(" ");
    say_hex((DWORD)stride);
    say(" ");
    say_hex(format);
    say(scan0 == NULL ? " own=" : " given=");
    say_status(status);
    say(made == NULL ? " null" : (made == (GPOBJ)UNSET ? " unset" : " made"));
    if (made != NULL && made != (GPOBJ)UNSET) {
        BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
        status = GdipBitmapLockBits(made, NULL, 1, format, &data);
        say(" ");
        say_status(status);
        say(" ");
        say_hex((DWORD)data.stride);
        if (data.scan0 == NULL) {
            say(" null");
        } else if (scan0 != NULL) {
            say(" ");
            say_hex((DWORD)(data.scan0 - scan0));
        } else {
            say(" ");
            say_hex((DWORD)data.scan0 & 7u);
        }
        GdipBitmapUnlockBits(made, &data);
        GdipDisposeImage(made);
    }
    end_line();
}

static void creates(void) {
    static const int SIZES[7] = {-2147483647 - 1, -1, 0, 1, 7, 33, 2147483647};
    static const int STRIDES[12] = {0, 1, 2, 3, 4, 5, 6, 8, 12, 64, -4, -64};
    static const DWORD ODD[12] = {0, 1, 0x00021809, 0x0026200b, 0x0000200a, 0x00220020, 0x0000200f, 0x00102004, 0x0002200a, 0xffffffff, 0x0f, 0x00022010};
    DWORD i, j;
    for (i = 0; i < 7; i++) {
        for (j = 0; j < 7; j++) {
            if (i > 2 && j > 2 && (i == 6 || j == 6)) {
                continue;
            }
            create(SIZES[i], SIZES[j], 0, ARGB, NULL);
            if (i > 1 && j > 1) {
                create(SIZES[i], SIZES[j], 132, ARGB, given);
            }
        }
    }
    for (i = 0; i < FORMATS; i++) {
        for (j = 1; j < 10; j++) {
            create((int)j, 2, 0, FORMAT[i], NULL);
        }
        for (j = 0; j < 12; j++) {
            create(3, 2, STRIDES[j], FORMAT[i], given + 1024);
        }
        create(3, 2, 5, FORMAT[i], NULL);
        create(3, 2, 4, FORMAT[i], NULL);
        create(3, 2, 64, FORMAT[i], NULL);
        create(3, 2, -64, FORMAT[i], NULL);
    }
    for (i = 0; i < 12; i++) {
        create(3, 2, 0, ODD[i], NULL);
        create(3, 2, 64, ODD[i], given);
    }
    create(3, 2, 64, ARGB, given + 1);
    create(3, 1, 0, ARGB, given);
    create(3, 1, 4, ARGB, given);
}

static void describe(GPOBJ image) {
    DWORD word = UNSET, other = UNSET, status;
    int size = -1;
    DWORD i;
    status = GdipGetImageDimension(image, &word, &other);
    say("dimension=");
    say_status(status);
    say_words(&word, 1);
    say_words(&other, 1);
    status = GdipGetImageWidth(image, &word);
    say(" width=");
    say_status(status);
    say_words(&word, 1);
    status = GdipGetImageHeight(image, &word);
    say(" height=");
    say_status(status);
    say_words(&word, 1);
    status = GdipGetImagePixelFormat(image, &word);
    say(" format=");
    say_status(status);
    say_words(&word, 1);
    status = GdipGetImageType(image, &word);
    say(" type=");
    say_status(status);
    say_words(&word, 1);
    status = GdipGetImageFlags(image, &word);
    say(" flags=");
    say_status(status);
    say_words(&word, 1);
    status = GdipGetImagePaletteSize(image, &size);
    say(" size=");
    say_status(status);
    say_words((const DWORD *)&size, 1);
    end_line();
    for (i = 0; i < 260; i++) {
        colors[i] = UNSET;
    }
    status = GdipGetImagePalette(image, colors, size);
    say("palette=");
    say_status(status);
    say_words(colors, (DWORD)size / 4u + 1u);
    end_line();
    refused("palette.short", GdipGetImagePalette(image, colors, size - 1));
    colors[0] = UNSET;
    colors[2] = UNSET;
    refused("palette.long", GdipGetImagePalette(image, colors, size + 1));
    say_words(colors, 3);
    end_line();
}

static void infos(void) {
    DWORD i;
    for (i = 0; i < FORMATS; i++) {
        GPOBJ image = new_bitmap(5, 3, FORMAT[i]);
        GPOBJ copy = NULL;
        describe(image);
        refused("clone", GdipCloneImage(image, &copy));
        describe(copy);
        GdipDisposeImage(copy);
        GdipDisposeImage(image);
        GdipCreateBitmapFromScan0(5, 3, 64, FORMAT[i], given, &image);
        describe(image);
        GdipDisposeImage(image);
    }
}

static void pixels(void) {
    static const int AT[10][2] = {{0, 0}, {4, 2}, {5, 0}, {0, 3}, {-1, 0}, {0, -1}, {-2147483647 - 1, 0}, {2147483647, 0}, {3, 1}, {1, 2}};
    DWORD i, j;
    for (i = 0; i < FORMATS; i++) {
        GPOBJ image = new_bitmap(5, 3, FORMAT[i]);
        for (j = 0; j < 10; j++) {
            DWORD color = UNSET;
            DWORD status = GdipBitmapSetPixel(image, AT[j][0], AT[j][1], (next_random() << 16) | next_random());
            say("pixel ");
            say_status(status);
            status = GdipBitmapGetPixel(image, AT[j][0], AT[j][1], &color);
            say(" ");
            say_status(status);
            if (status == 0) {
                say_words(&color, 1);
            }
            end_line();
        }
        refused("pixel.null_out", GdipBitmapGetPixel(image, 0, 0, NULL));
        refused("pixel.outside_null_out", GdipBitmapGetPixel(image, 9, 0, NULL));
        GdipDisposeImage(image);
    }
}

/* 写しが、呼び元の画素から離れているか。 */
static void clones(void) {
    GPOBJ image = NULL, copy = NULL;
    BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
    DWORD i, color = 0;
    for (i = 0; i < 256; i++) {
        given[i] = (PIXEL_BYTE)(i * 7);
    }
    GdipCreateBitmapFromScan0(5, 3, -32, ARGB, given + 64, &image);
    refused("clone.given", GdipCloneImage(image, &copy));
    given[64] = 0;
    GdipBitmapGetPixel(image, 0, 0, &color);
    say("source");
    say_words(&color, 1);
    refused("", GdipBitmapGetPixel(copy, 0, 0, &color));
    say_words(&color, 1);
    refused(" lock", GdipBitmapLockBits(copy, NULL, 3, ARGB, &data));
    say_words((const DWORD *)&data, 4);
    say(data.scan0 >= given && data.scan0 < given + 4096 ? " shared" : " apart");
    end_line();
    GdipBitmapUnlockBits(copy, &data);
    /* 写しの元を先に消しても使える。 */
    GdipDisposeImage(image);
    GdipBitmapGetPixel(copy, 4, 2, &color);
    say("last");
    say_words(&color, 1);
    end_line();
    GdipDisposeImage(copy);
}

static void refusals(void) {
    GPOBJ image = new_bitmap(2, 2, ARGB), made = (GPOBJ)UNSET;
    DWORD word = UNSET;
    int size = 0;
    refused("create.null_out", GdipCreateBitmapFromScan0(2, 2, 0, ARGB, NULL, NULL));
    refused("clone.null_out", GdipCloneImage(image, NULL));
    refused("clone.null", GdipCloneImage(NULL, &made));
    say(made == NULL ? "null" : (made == (GPOBJ)UNSET ? "unset" : "made"));
    end_line();
    refused("dispose.null", GdipDisposeImage(NULL));
    refused("dimension.null", GdipGetImageDimension(NULL, &word, &word));
    refused("dimension.null_width", GdipGetImageDimension(image, NULL, &word));
    refused("dimension.null_height", GdipGetImageDimension(image, &word, NULL));
    refused("width.null", GdipGetImageWidth(NULL, &word));
    refused("width.null_out", GdipGetImageWidth(image, NULL));
    refused("height.null", GdipGetImageHeight(NULL, &word));
    refused("height.null_out", GdipGetImageHeight(image, NULL));
    refused("format.null", GdipGetImagePixelFormat(NULL, &word));
    refused("format.null_out", GdipGetImagePixelFormat(image, NULL));
    refused("type.null", GdipGetImageType(NULL, &word));
    refused("type.null_out", GdipGetImageType(image, NULL));
    refused("flags.null", GdipGetImageFlags(NULL, &word));
    refused("flags.null_out", GdipGetImageFlags(image, NULL));
    refused("size.null", GdipGetImagePaletteSize(NULL, &size));
    refused("size.null_out", GdipGetImagePaletteSize(image, NULL));
    refused("palette.null", GdipGetImagePalette(NULL, colors, 1040));
    refused("palette.null_out", GdipGetImagePalette(image, NULL, 1040));
    refused("palette.zero", GdipGetImagePalette(image, colors, 0));
    refused("palette.negative", GdipGetImagePalette(image, colors, -1));
    refused("palette.set_null", GdipSetImagePalette(image, NULL));
    refused("palette.set_null_image", GdipSetImagePalette(NULL, colors));
    refused("pixel.null", GdipBitmapGetPixel(NULL, 0, 0, &word));
    refused("pixel.set_null", GdipBitmapSetPixel(NULL, 0, 0, 0));
    GdipDisposeImage(image);
}

/* 替えたパレット。色の数は絵の色の並びと違ってもよいか。 */
static void palettes(void) {
    static const DWORD COUNTS[8] = {0, 1, 2, 3, 16, 17, 256, 257};
    DWORD i, j, k;
    for (i = 0; i < 4; i++) {
        for (j = 0; j < 8; j++) {
            static DWORD wanted[260];
            GPOBJ image = new_bitmap(4, 1, FORMAT[i == 3 ? 9 : i]);
            int size = -1;
            wanted[0] = 0x1234 + j;
            wanted[1] = COUNTS[j];
            for (k = 0; k < 257; k++) {
                wanted[2 + k] = 0x80000000 + k * 0x010307u;
            }
            say("set ");
            say_hex(i);
            say(" ");
            say_hex(COUNTS[j]);
            refused("", GdipSetImagePalette(image, wanted));
            refused("size", GdipGetImagePaletteSize(image, &size));
            say_words((const DWORD *)&size, 1);
            for (k = 0; k < 260; k++) {
                colors[k] = UNSET;
            }
            refused(" get", GdipGetImagePalette(image, colors, size));
            say_words(colors, 3);
            say_words(colors + size / 4 - 1, 2);
            end_line();
            for (k = 0; k < 4; k++) {
                DWORD color = UNSET;
                refused("put", GdipBitmapSetPixel(image, (int)k, 0, 0xff000000 + k * 0x204060u));
                refused("pixel", GdipBitmapGetPixel(image, (int)k, 0, &color));
                say_words(&color, 1);
                end_line();
            }
            GdipDisposeImage(image);
        }
    }
}

void entry(void) {
    GPOBJ made = (GPOBJ)UNSET;
    DWORD token, word = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipbmp: start\r\n");
    SetLastError(MARK);
    refused("stopped.create", GdipCreateBitmapFromScan0(2, 2, 0, ARGB, NULL, &made));
    refused("stopped.create_null", GdipCreateBitmapFromScan0(0, 2, 0, ARGB, NULL, NULL));
    refused("stopped.width", GdipGetImageWidth(NULL, &word));
    refused("stopped.dispose", GdipDisposeImage(NULL));
    refused("stopped.clone", GdipCloneImage(NULL, &made));
    refused("stopped.pixel", GdipBitmapGetPixel(NULL, 0, 0, &word));
    token = gp_start();
    creates();
    infos();
    pixels();
    clones();
    palettes();
    refusals();
    GdiplusShutdown(token);
    say("gdipbmp: end\r\n");
    gp_flush();
    ExitProcess(42);
}
