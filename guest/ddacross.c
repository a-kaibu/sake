/*
 * システムメモリの、いろいろな形式の面とビデオメモリの面の間の転送と、主面への転送。
 *
 * DXT の面は測らない: 808 の Windows では、DirectDraw がプロセスのヒープを壊して終わる。
 */
#include "ddmake.h"
#include "gdi.h"
#include "paint.h"

typedef HRESULT(WINAPI *BLT)(void *self, DWORD *to, void *source, DWORD *from, DWORD flags, DWORD *fx);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD *rect, DWORD *desc, DWORD flags, HANDLE event);

struct form {
    const char *name;
    DWORD format[7];
};

#define TARGET_COUNT 7
static const struct form TARGETS[TARGET_COUNT] = {
    {"rgb565", {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
    {"rgb555", {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0}},
    {"a1rgb5", {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000}},
    {"rgb32", {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}},
    {"argb32", {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}},
    {"a4rgb4", {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000}},
    {"pal8", {0x60, 0, 8, 0, 0, 0, 0}},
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
    {"a1rgb5", {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000}},
    {"a4rgb4", {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000}},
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
    {"pal8", {0x60, 0, 8, 0, 0, 0, 0}},
    {"argb32", {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}},
    {"rgb555", {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0}},
    {"rgb565", {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
    {"rgb32", {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}},
};

static DWORD got[31];

static BYTE *open_pixels(void *surface) {
    DWORD i;
    for (i = 0; i < 31; i++) {
        got[i] = 0;
    }
    got[0] = 0x7c;
    if (((LOCK)SLOT(surface, 25))(surface, NULL, got, 1, NULL) != 0) {
        /* 面が失われた。後の測定は表示装置に触れるので、ここで終える。 */
        put(" unlocked\r\n");
        ExitProcess(1);
    }
    return (BYTE *)got[9];
}

static void close_pixels(void *surface) {
    ((CALL2)SLOT(surface, 32))(surface, NULL);
}

static void *made(const struct form *form, DWORD caps, DWORD width, DWORD height) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {caps, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *surface;
    DWORD i;
    wanted.width = width;
    wanted.height = height;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = form->format[i];
    }
    if (make(0, &wanted, &surface) != 0) {
        return NULL;
    }
    return surface;
}

static void store(BYTE *at, DWORD bytes, DWORD value) {
    if (bytes == 4) {
        *(DWORD *)at = value;
    } else if (bytes == 2) {
        *(WORD *)at = (WORD)value;
    } else {
        *at = (BYTE)value;
    }
}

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
static void primary(void) {
    static const DWORD PLACES[] = {PLAIN | SYSTEM, PLAIN | VIDEO};
    static const struct form RGB24 = {"rgb24", {0x40, 0, 24, 0xff0000, 0xff00, 0xff, 0}};
    HWND window = CreateWindowExA(0, "STATIC", "", 0x90000000u, 40, 40, 64, 64, NULL, NULL, NULL, NULL);
    struct wanted wanted = {HAS_CAPS, 0, 0, 0, {0x200, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *clipper = NULL;
    void *front;
    DWORD place;
    DWORD i;
    if (make(0, &wanted, &front) != 0 || ((CALL4)SLOT(dd[0], 4))(dd[0], NULL, &clipper, NULL) != 0) {
        put("no primary\r\n");
        ExitProcess(1);
    }
    ((CALL3)SLOT(clipper, 8))(clipper, NULL, window);
    ((CALL2)SLOT(front, 28))(front, clipper);
    for (place = 0; place < 2; place++) {
        for (i = 0; i <= TARGET_COUNT; i++) {
            const struct form *form = i == TARGET_COUNT ? &RGB24 : &TARGETS[i];
            DWORD ends[8] = {40, 40, 56, 48, 0, 0, 16, 8};
            void *source = made(form, PLACES[place], 16, 8);
            BYTE *pixels;
            put("primary");
            word("place", place);
            put(" ");
            put(form->name);
            if (source == NULL) {
                put(" unmade\r\n");
                continue;
            }
            pixels = open_pixels(source);
            store(pixels, 1, 0);
            close_pixels(source);
            word("same", (DWORD)((BLT)SLOT(front, 5))(front, ends, source, ends + 4, 0x1000000, NULL));
            ends[2] = 72;
            ends[3] = 64;
            word("grow", (DWORD)((BLT)SLOT(front, 5))(front, ends, source, ends + 4, 0x1000000, NULL));
            put("\r\n");
            release(source);
        }
    }
    release(front);
    release(clipper);
    DestroyWindow(window);
}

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
    primary();
    end_all();
    put("ddacross: exit\r\n");
    ExitProcess(42);
}
