/*
 * ビデオメモリの面の間の転送が、拡大と縮小でどの画素を写すか、キーがどの画素を透かすか。
 *
 * 転送元が A4R4G4B4 か 8 ビットの色表の、キー付きの転送は測らない: 808 の表示装置 (RTX 2080 Ti) が障害を起こして止まり、面が失われる。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *BLT)(void *self, DWORD *to, void *source, DWORD *from, DWORD flags, DWORD *fx);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD *rect, DWORD *desc, DWORD flags, HANDLE event);

struct form {
    const char *name;
    DWORD format[7];
    /* 色のどこかのビットだけを変えた値と、色でないビット。 */
    DWORD near[3];
    DWORD spare;
};

static const struct form FORMS[] = {
    {"rgb555", {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0}, {0x0001, 0x0020, 0x4000}, 0x8000},
    {"rgb565", {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}, {0x0001, 0x0020, 0x8000}, 0},
    {"a1rgb5", {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000}, {0x0001, 0x0020, 0x4000}, 0x8000},
    {"rgb32", {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}, {0x00000001, 0x00000100, 0x00800000}, 0xff000000},
    {"argb32", {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}, {0x00000001, 0x00000100, 0x00800000}, 0xff000000},
    {"a4rgb4", {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000}, {1, 0x10, 0x800}, 0xf000},
};
#define KEYED_COUNT 5
#define RGB565 1
#define RGB32 3
#define A4RGB4 5

static DWORD got[31];
static DWORD fx[25];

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

static void *made(const struct form *form, DWORD width, DWORD height) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {PLAIN | VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *surface;
    DWORD i;
    wanted.width = width;
    wanted.height = height;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = form->format[i];
    }
    if (make(0, &wanted, &surface) != 0) {
        put("unmade\r\n");
        ExitProcess(1);
    }
    return surface;
}

static void store(BYTE *at, DWORD bytes, DWORD value) {
    DWORD i;
    for (i = 0; i < bytes; i++) {
        at[i] = (BYTE)(value >> (8 * i));
    }
}

static DWORD load(const BYTE *at, DWORD bytes) {
    DWORD value = 0;
    DWORD i;
    for (i = 0; i < bytes; i++) {
        value |= (DWORD)at[i] << (8 * i);
    }
    return value;
}

/* 転送元の画素の青へ横の番号、緑へ縦の番号の、下の 4 ビットを書く。 */
static void number(void *surface, DWORD bytes, DWORD size) {
    BYTE *pixels = open_pixels(surface);
    DWORD x;
    DWORD y;
    for (y = 0; y < size; y++) {
        for (x = 0; x < size; x++) {
            DWORD value = bytes == 4 ? (x & 15) * 0x11 + (y & 15) * 0x1100 : (x & 15) + (y & 15) * 0x10;
            store(pixels + y * got[4] + x * bytes, bytes, value);
        }
    }
    close_pixels(surface);
}

/* `down` の向きへ `from` 画素を `to` 画素にし、写った番号の下の 4 ビットを並べる。 */
static void scale(void *target, void *source, const char *name, DWORD down, DWORD from, DWORD to, DWORD at, DWORD into) {
    DWORD ends[8] = {0, 0, 1, 1, 0, 0, 1, 1};
    char text[2] = {0, 0};
    BYTE *pixels;
    HRESULT hr;
    DWORD i;
    ends[down] = into;
    ends[2 + down] = into + to;
    ends[4 + down] = at;
    ends[6 + down] = at + from;
    hr = ((BLT)SLOT(target, 5))(target, ends, source, ends + 4, 0x1000000, NULL);
    put(name);
    put(down != 0 ? " down" : " across");
    word("from", from);
    word("to", to);
    word("at", at);
    word("into", into);
    word("hr", (DWORD)hr);
    put(" ");
    pixels = open_pixels(target);
    for (i = into; i < into + to; i++) {
        DWORD value = load(down != 0 ? pixels + i * got[4] : pixels + i * 4, 4);
        text[0] = "0123456789abcdef"[(((value >> (down != 0 ? 8 : 0)) & 15) - at) & 15];
        put(text);
    }
    close_pixels(target);
    put("\r\n");
}

static void scales(const struct form *form) {
    static const DWORD LONG[][2] = {{16, 7}, {7, 16}, {16, 40}, {40, 16}, {100, 33}, {33, 100}, {90, 72}, {72, 90}, {64, 128}, {128, 64}, {127, 128}, {128, 127}};
    void *source = made(form, 144, 144);
    void *target = made(&FORMS[RGB32], 144, 144);
    DWORD down;
    DWORD from;
    DWORD to;
    DWORD i;
    number(source, form->format[2] / 8, 144);
    for (down = 0; down < 2; down++) {
        for (from = 1; from < 10; from++) {
            for (to = 1; to < 21; to++) {
                scale(target, source, form->name, down, from, to, 0, 0);
            }
        }
        for (i = 0; i < sizeof LONG / sizeof LONG[0]; i++) {
            scale(target, source, form->name, down, LONG[i][0], LONG[i][1], 0, 0);
            scale(target, source, form->name, down, LONG[i][0], LONG[i][1], 3, 5);
        }
        scale(target, source, form->name, down, 7, 16, 1, 0);
        scale(target, source, form->name, down, 7, 16, 0, 1);
        scale(target, source, form->name, down, 7, 16, 11, 13);
    }
    release(target);
    release(source);
}

/* キーに近い 8 つの画素の一行を写し、書かれた画素を 1、透けた画素を 0 で並べる。後の行は 2 倍に広げた 16 画素。 */
static void keyed(const struct form *from, const struct form *to, DWORD spare, DWORD wide, DWORD over) {
    DWORD base = 0x00355335u & (from->format[2] == 16 ? 0x7fffu : 0xffffffu);
    DWORD high = from->spare & (0u - from->spare);
    DWORD key[2];
    DWORD pixels[8];
    DWORD ends[8] = {0, 0, 8, 1, 0, 0, 8, 1};
    DWORD in = from->format[2] / 8;
    DWORD out_bytes = to->format[2] / 8;
    void *source = made(from, 8, 1);
    void *target = made(to, 16, 1);
    BYTE *bytes;
    HRESULT hr;
    DWORD i;
    pixels[0] = base;
    pixels[1] = base | from->spare;
    pixels[2] = base | high;
    pixels[3] = base ^ from->near[0];
    pixels[4] = base ^ from->near[1];
    pixels[5] = base ^ from->near[2];
    pixels[6] = (base ^ from->near[0]) | from->spare;
    pixels[7] = 0;
    key[0] = key[1] = spare == 0 ? base : spare == 1 ? base | from->spare : spare == 2 ? base | high : 0;
    ends[2] = wide != 0 ? 16 : 8;
    bytes = open_pixels(source);
    for (i = 0; i < 8; i++) {
        store(bytes + i * in, in, pixels[i]);
    }
    close_pixels(source);
    bytes = open_pixels(target);
    for (i = 0; i < 16; i++) {
        store(bytes + i * out_bytes, out_bytes, 0x12481248u);
    }
    close_pixels(target);
    for (i = 0; i < 25; i++) {
        fx[i] = 0;
    }
    fx[0] = 100;
    fx[23] = key[0];
    fx[24] = key[0];
    if (over == 0) {
        ((CALL3)SLOT(source, 29))(source, (void *)8, key);
    }
    hr = ((BLT)SLOT(target, 5))(target, ends, source, ends + 4, 0x1000000 | (over != 0 ? 0x10000 : 0x8000), fx);
    put(from->name);
    put(" ");
    put(to->name);
    word("key", key[0]);
    word("wide", wide);
    word("over", over);
    word("hr", (DWORD)hr);
    put(" ");
    bytes = open_pixels(target);
    for (i = 0; i < 16; i++) {
        put(load(bytes + i * out_bytes, out_bytes) == (0x12481248u & (out_bytes == 4 ? 0xffffffffu : 0xffffu)) ? "0" : "1");
    }
    close_pixels(target);
    put("\r\n");
    release(target);
    release(source);
}

void entry(void) {
    DWORD from;
    DWORD to;
    DWORD spare;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddscale: start\r\n");
    open_all(EX);
    scales(&FORMS[RGB32]);
    scales(&FORMS[A4RGB4]);
    for (from = 0; from < KEYED_COUNT; from++) {
        for (to = 0; to < KEYED_COUNT; to++) {
            for (spare = 0; spare < 4; spare++) {
                keyed(&FORMS[from], &FORMS[to], spare, 0, 0);
                keyed(&FORMS[from], &FORMS[to], spare, 0, 1);
                keyed(&FORMS[from], &FORMS[to], spare, 1, 0);
            }
        }
    }
    end_all();
    put("ddscale: exit\r\n");
    ExitProcess(42);
}
