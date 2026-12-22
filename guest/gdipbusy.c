/*
 * GDI+ の絵を貸し出している間に答える状態を、貸し出し・返却・一点の読み書き・拒まれる貸し出しの全ての短い並びで測る。
 *
 * 併せて、変換の無い色の並び (0x200f と 0) の絵と、パレットに無い番号の画素、行の幅が 32 ビットを超える貸し出し。
 */
#include "gdiplus.h"
#include "gdipbmp.h"

IMPORT DWORD WINAPI GdipGetImageFlags(GPOBJ image, DWORD *flags);
IMPORT DWORD WINAPI GdipGetImageHeight(GPOBJ image, DWORD *height);
IMPORT DWORD WINAPI GdipGetImagePaletteSize(GPOBJ image, int *size);

#define RGB24 0x00021808u

static PIXEL_BYTE given[1024];

/* 一つの字が一つの呼び出し。字と状態を続けて書く。 */
static void step(GPOBJ image, char name, BITMAPDATA *data) {
    static const int BAD[4] = {0, 0, 9, 9};
    BITMAPDATA fresh;
    DWORD status = 0, color = 0;
    char text[2];
    text[0] = name;
    text[1] = 0;
    say(text);
    if (name == 'r') {
        status = GdipBitmapLockBits(image, NULL, 1, ARGB, &fresh);
    } else if (name == 'w') {
        status = GdipBitmapLockBits(image, NULL, 2, RGB24, &fresh);
    } else if (name == 'u') {
        status = GdipBitmapUnlockBits(image, data);
    } else if (name == 'g') {
        status = GdipBitmapGetPixel(image, 0, 0, &color);
    } else if (name == 's') {
        status = GdipBitmapSetPixel(image, 0, 0, 5);
    } else {
        status = GdipBitmapLockBits(image, BAD, 1, ARGB, &fresh);
    }
    if (status == 0 && (name == 'r' || name == 'w')) {
        *data = fresh;
    }
    say_status(status);
}

static void sequences(void) {
    static const char STEPS[] = "rwugsb";
    static const char *const LONG[8] = {"ururr", "uruurr", "urugrr", "ururuwg", "uruwurs", "rurur", "wuuruww", "urur"};
    DWORD length, count = 1, n, i, k;
    for (length = 1; length < 4; length++) {
        count *= 6;
        for (n = 0; n < count; n++) {
            GPOBJ image = new_bitmap(3, 3, ARGB);
            BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
            for (i = 0, k = n; i < length; i++, k /= 6) {
                step(image, STEPS[k % 6], &data);
            }
            end_line();
            GdipDisposeImage(image);
        }
    }
    for (n = 0; n < 8; n++) {
        GPOBJ image = new_bitmap(3, 3, ARGB);
        BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
        for (i = 0; LONG[n][i] != 0; i++) {
            step(image, LONG[n][i], &data);
        }
        end_line();
        GdipDisposeImage(image);
    }
}

/* 失敗した返却の跡は、分かれた写しに移らない。 */
static void traces(void) {
    DWORD order;
    for (order = 0; order < 2; order++) {
        BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
        GPOBJ image = new_bitmap(3, 3, ARGB), copy = NULL;
        say("trace ");
        if (order == 0) {
            step(image, 'u', &data);
        }
        GdipCloneImage(image, &copy);
        if (order != 0) {
            step(image, 'u', &data);
        }
        step(copy, 'r', &data);
        step(copy, 'g', &data);
        step(image, 'r', &data);
        step(image, 'g', &data);
        end_line();
        GdipDisposeImage(copy);
        GdipDisposeImage(image);
    }
}

/* 変換の無い色の並びの絵。 */
static void odd(DWORD format) {
    GPOBJ image = NULL, copy = NULL;
    BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
    DWORD word = UNSET, i;
    int size = -1;
    for (i = 0; i < sizeof given; i++) {
        given[i] = (PIXEL_BYTE)(i * 5 + 3);
    }
    say("odd ");
    say_hex(format);
    refused("", GdipCreateBitmapFromScan0(3, 2, 16, format, given, &image));
    refused("flags", GdipGetImageFlags(image, &word));
    say_words(&word, 1);
    refused(" size", GdipGetImagePaletteSize(image, &size));
    say_words((const DWORD *)&size, 1);
    word = UNSET;
    refused(" get", GdipBitmapGetPixel(image, 0, 0, &word));
    refused(" outside", GdipBitmapGetPixel(image, 3, 0, &word));
    refused("set", GdipBitmapSetPixel(image, 0, 0, 0x80102030));
    say_bytes(given, 16);
    end_line();
    refused("lock.own", GdipBitmapLockBits(image, NULL, 1, format, &data));
    say_words((const DWORD *)&data, 4);
    refused("", GdipBitmapUnlockBits(image, &data));
    refused("lock.read", GdipBitmapLockBits(image, NULL, 1, ARGB, &data));
    say_words((const DWORD *)&data, 4);
    refused("", GdipBitmapUnlockBits(image, &data));
    refused("lock.write", GdipBitmapLockBits(image, NULL, 2, ARGB, &data));
    say_words((const DWORD *)&data, 4);
    refused("", GdipBitmapUnlockBits(image, &data));
    refused("clone", GdipCloneImage(image, &copy));
    refused("clone.set", GdipBitmapSetPixel(copy, 1, 0, 0x80102030));
    refused("clone.lock", GdipBitmapLockBits(copy, NULL, 1, format, &data));
    say_words((const DWORD *)&data, 4);
    refused("", GdipBitmapUnlockBits(copy, &data));
    refused("clone.dispose", GdipDisposeImage(copy));
    refused("dispose", GdipDisposeImage(image));
}

/* パレットに無い番号の画素と、替えたパレットの絵の印。 */
static void strays(void) {
    static const DWORD PALETTE[5] = {0, 3, 0xff112233, 0x80445566, 0x00778899};
    DWORD i, j;
    for (j = 0; j < 3; j++) {
        GPOBJ image = NULL;
        BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
        DWORD word = 0;
        for (i = 0; i < 16; i++) {
            given[i] = (PIXEL_BYTE)(i * 0x3b + 0x12);
        }
        given[2] = 1;
        given[3] = 2;
        GdipCreateBitmapFromScan0(8, 1, 16, FORMAT[j], given, &image);
        say("stray ");
        say_hex(FORMAT[j]);
        refused("", GdipSetImagePalette(image, PALETTE));
        for (i = 0; i < 8; i++) {
            word = UNSET;
            say_status(GdipBitmapGetPixel(image, (int)i, 0, &word));
            say_words(&word, 1);
            say(" ");
        }
        say_status(GdipBitmapLockBits(image, NULL, 1, ARGB, &data));
        say(" ");
        say_bytes(data.scan0, 32);
        GdipBitmapUnlockBits(image, &data);
        end_line();
        refused("stray.flags", GdipGetImageFlags(image, &word));
        say_words(&word, 1);
        end_line();
        GdipDisposeImage(image);
    }
}

/* 呼び元の画素を使う絵の高さの限りと、行の幅が 32 ビットを超える貸し出し。 */
static void wide(void) {
    static const int SIZES[13][3] = {
        {0x10000000, 1, 16}, {0x04000000, 1, 16}, {0x02000000, 1, 16}, {2147483647, 1, 16}, {1, 0x7fffffff, 16}, {1, 0x08000000, 16}, {1, 0x07ffffff, 16},
        {1, 0x07fffffe, 16}, {1, 0x7fffffff, 132}, {1, 0x7fffffff, -132}, {1, 0x7fffffff, 4}, {1, 0x7fffffff, -4}, {1, 1, 0x7ffffffc},
    };
    DWORD i;
    for (i = 0; i < 13; i++) {
        GPOBJ image = NULL;
        BITMAPDATA data = {99, 98, 97, 96, NULL, 95};
        DWORD height = UNSET;
        say("wide ");
        say_words((const DWORD *)SIZES[i], 3);
        refused("", GdipCreateBitmapFromScan0(SIZES[i][0], SIZES[i][1], SIZES[i][2], ARGB, given, &image));
        refused("height", GdipGetImageHeight(image, &height));
        say_words(&height, 1);
        end_line();
        if (i < 4) {
            refused("wide.lock", GdipBitmapLockBits(image, NULL, 2, 0x0034400d, &data));
            say_words((const DWORD *)&data, 4);
            say_words(&data.reserved, 1);
            end_line();
            refused("wide.unlock", GdipBitmapUnlockBits(image, &data));
        }
        GdipDisposeImage(image);
    }
}

/* 記述の印と色の並びを書き換えて返す。 */
static void altered(void) {
    static const DWORD RESERVED[7] = {0x10003, 2, 4, 6, 0x10004, 0x10006, 0x1fffa};
    static const DWORD OTHER[4] = {ARGB, 0, 0x00101004, 0x0000200f};
    DWORD i;
    for (i = 0; i < 11; i++) {
        static const int RECT[4] = {1, 0, 2, 1};
        GPOBJ image = new_bitmap(4, 1, ARGB);
        BITMAPDATA data = {0, 0, 0, 0, NULL, 0};
        DWORD y;
        GdipBitmapLockBits(image, RECT, 3, RGB24, &data);
        for (y = 0; y < 8; y++) {
            data.scan0[y] = (PIXEL_BYTE)(16 + y);
        }
        if (i < 7) {
            data.reserved = RESERVED[i];
        } else {
            data.format = OTHER[i - 7];
        }
        say("altered ");
        say_hex(data.reserved);
        say(" ");
        say_hex(data.format);
        refused("", GdipBitmapUnlockBits(image, &data));
        say_status(GdipBitmapLockBits(image, NULL, 1, ARGB, &data));
        say(" ");
        say_bytes(data.scan0, 16);
        end_line();
        GdipBitmapUnlockBits(image, &data);
        GdipDisposeImage(image);
    }
}

void entry(void) {
    DWORD token;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    say("gdipbusy: start\r\n");
    token = gp_start();
    sequences();
    traces();
    odd(0x0000200f);
    odd(0);
    strays();
    altered();
    wide();
    GdiplusShutdown(token);
    say("gdipbusy: end\r\n");
    gp_flush();
    ExitProcess(42);
}
