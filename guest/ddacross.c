/*
 * システムメモリの、いろいろな形式の面とビデオメモリの面の間の転送。
 *
 * DXT の面は測らない: 808 の Windows では、DirectDraw がプロセスのヒープを壊して終わる。
 */
#include "ddpix.h"

#define TARGET_COUNT 7
static const struct form TARGETS[TARGET_COUNT] = {
    IS_RGB565, IS_RGB555, IS_A1RGB5, IS_RGB32, IS_ARGB32, IS_A4RGB4, IS_PAL8,
};

static const struct form SOURCES[] = {
    {"yuy2", {0x4, 0x32595559, 0, 0, 0, 0, 0}},
    {"uyvy", {0x4, 0x59565955, 0, 0, 0, 0, 0}},
    {"pal4", {0x48, 0, 4, 0, 0, 0, 0}},
    {"pal2", {0x1040, 0, 2, 0, 0, 0, 0}},
    {"pal1", {0x840, 0, 1, 0, 0, 0, 0}},
    {"a8", {0x2, 0, 8, 0, 0, 0, 0}},
    {"l8", {0x20000, 0, 8, 0xff, 0, 0, 0}},
    {"a8l8", {0x20001, 0, 16, 0xff, 0, 0, 0xff00}},
    {"v8u8", {0x80000, 0, 16, 0xff, 0xff00, 0, 0}},
    IS_A1RGB5,
    IS_A4RGB4,
    {"r3g3b2", {0x40, 0, 8, 0xe0, 0x1c, 0x3, 0}},
    {"rgb24", {0x40, 0, 24, 0xff0000, 0xff00, 0xff, 0}},
    {"a8p8", {0x61, 0, 16, 0, 0, 0, 0xff00}},
    {"a8rgb332", {0x41, 0, 16, 0xe0, 0x1c, 0x3, 0xff00}},
    {"a4l4", {0x20001, 0, 8, 0xf, 0, 0, 0xf0}},
    {"v5u5l6", {0xc0000, 0, 16, 0x1f, 0x3e0, 0xfc00, 0}},
    {"v8u8l8", {0xc0000, 0, 32, 0xff, 0xff00, 0xff0000, 0}},
    {"rgb444", {0x40, 0, 16, 0xf00, 0xf0, 0xf, 0}},
    {"bgr24", {0x40, 0, 24, 0xff, 0xff00, 0xff0000, 0}},
    {"bgr32", {0x40, 0, 32, 0xff, 0xff00, 0xff0000, 0}},
    {"abgr32", {0x41, 0, 32, 0xff, 0xff00, 0xff0000, 0xff000000}},
    {"premul", {0x8041, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}},
    IS_PAL8,
    IS_ARGB32,
    IS_RGB555,
    IS_RGB565,
    IS_RGB32,
};

/* システムメモリの面から、ビデオメモリの面と、ビデオメモリの面からシステムメモリの面へ。 */
static void across(const struct form *from, const struct form *to, DWORD back) {
    void *source = made(from, TEXTURE | SYSTEM, 16, 8);
    void *target = made(to, PLAIN | VIDEO, 16, 8);
    DWORD bytes = to->format[2] / 8;
    DWORD ends[8] = {0, 0, 16, 8, 4, 4, 12, 8};
    DWORD grown;
    BYTE *pixels;
    DWORD i;
    DWORD length;
    DWORD x;
    DWORD y;
    if (source == NULL) {
        source = made(from, PLAIN | SYSTEM, 16, 8);
    }
    put(from->name);
    put(back != 0 ? " from " : " to ");
    put(to->name);
    if (source == NULL || target == NULL) {
        put(" unmade\r\n");
        return;
    }
    pixels = open_pixels(source);
    length = got[4] * 8;
    for (i = 0; i < length; i++) {
        pixels[i] = (BYTE)(i * 29 + 7);
    }
    close_pixels(source);
    for (grown = 0; grown < 2; grown++) {
        DWORD sum = 0x811c9dc5u;
        HRESULT hr;
        pixels = open_pixels(target);
        for (y = 0; y < 8; y++) {
            for (x = 0; x < 16 * bytes; x++) {
                pixels[y * got[4] + x] = (BYTE)(x * 13 + y);
            }
        }
        close_pixels(target);
        if (back != 0) {
            hr = ((BLT)SLOT(source, 5))(source, NULL, target, grown != 0 ? ends + 4 : NULL, 0x1000000, NULL);
        } else {
            hr = ((BLT)SLOT(target, 5))(target, NULL, source, grown != 0 ? ends + 4 : NULL, 0x1000000, NULL);
        }
        word("hr", (DWORD)hr);
        pixels = open_pixels(back != 0 ? source : target);
        if (back != 0) {
            for (i = 0; i < length; i++) {
                sum = (sum ^ pixels[i]) * 0x01000193u;
            }
        } else {
            for (y = 0; y < 8; y++) {
                for (x = 0; x < 16 * bytes; x++) {
                    sum = (sum ^ pixels[y * got[4] + x]) * 0x01000193u;
                }
            }
        }
        close_pixels(back != 0 ? source : target);
        word("sum", sum);
    }
    put("\r\n");
    release(target);
    release(source);
}

/* クリッパにウィンドウを付けた主面への、同じ大きさと拡大の転送の答え。 */
void entry(void) {
    DWORD i;
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddacross: start\r\n");
    open_all(EX);
    for (i = 0; i < sizeof SOURCES / sizeof SOURCES[0]; i++) {
        for (k = 0; k < TARGET_COUNT; k++) {
            across(&SOURCES[i], &TARGETS[k], 0);
            across(&SOURCES[i], &TARGETS[k], 1);
        }
    }
    end_all();
    put("ddacross: exit\r\n");
    ExitProcess(42);
}
