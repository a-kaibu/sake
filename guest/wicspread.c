/*
 * ディザの途中からの写しの測定: 誤差を配るディザ (8) を、上の行から続けずに、または矩形で写したときの画素と、16 ビットの形式の並べる
 * ディザ (1) の、半端な幅の矩形の画素。
 */
#include "wic.h"

static void *wic;
static DWORD seed;
static unsigned char pixels[1024];
static unsigned char got[1024];

static DWORD next(void) {
    seed = seed * 214013u + 2531011u;
    return seed >> 16;
}

static void *made(DWORD slot) {
    void *object = NULL;
    CALL1(wic, slot, &object);
    return object;
}

static void *noise(DWORD format, DWORD stride) {
    void *object = NULL;
    DWORD i;
    for (i = 0; i < sizeof pixels; i++) {
        pixels[i] = (unsigned char)next();
    }
    bytes("noise", pixels, stride * 16);
    CALL7(wic, NEW_BITMAP_MEMORY, 16, 16, &formats[format].guid, stride, stride * 16, pixels, &object);
    SetLastError(MARK);
    return object;
}

static void *converter(void *source, DWORD format, DWORD dither, DWORD kind) {
    void *object = made(NEW_CONVERTER);
    CALL7(object, INITIALIZE, source, &formats[format].guid, dither, NULL, 0, 0, kind);
    SetLastError(MARK);
    return object;
}

/* 矩形 (x, y, w, h は 4 ビットずつの w - 1 と h - 1) の一つの写し。 */
static void copy(void *from, DWORD format, DWORD rect) {
    WICRECT part;
    DWORD stride;
    part.x = (int)(rect >> 12);
    part.y = (int)(rect >> 8 & 15);
    part.w = (int)((rect >> 4 & 15) + 1);
    part.h = (int)((rect & 15) + 1);
    stride = ((DWORD)part.w * formats[format].bits + 7) / 8;
    fill(got, 0, stride * (DWORD)part.h);
    put("  ");
    put_hex(rect);
    show(" copy", CALL4(from, COPY_PIXELS, &part, stride, stride * (DWORD)part.h, got));
    bytes("   is", got, stride * (DWORD)part.h);
}

/* 0xffff までを続けて写す並び。0 の矩形は無いので、0 は並びの終わり。 */
static const DWORD steps[][6] = {
    {0x00ff, 0x00ff},                         /* 全て、全て */
    {0x01f0},                                 /* 二行目から */
    {0x02f0},
    {0x05f0, 0x06f0, 0x07f0},
    {0x05f0, 0x05f0},
    {0x05f0, 0x04f0},
    {0x05f0, 0x07f0},
    {0x00f0, 0x02f0},
    {0x00f2, 0x03f0, 0x03f0, 0x04f0},
    {0x00f0, 0x00f0, 0x01f0},
    {0x3080},                                 /* 途中の列 */
    {0x3180},
    {0x3080, 0x3180},
    {0x3080, 0x01f0},
    {0x00f0, 0x3180},
    {0x00f0, 0x3180, 0x02f0},
    {0x00f0, 0x3180, 0x5250},
    {0x00f1, 0x0270, 0x8270},
    {0x3284},
    {0x00ff, 0x3284},
    {0x00ff, 0x3284, 0x3384},
    {0x00ff, 0x01f0},
};

void entry(void) {
    static const DWORD formats_of[] = {F_IDX8, F_BW, 2, F_IDX4};
    static const DWORD kinds[] = {7, 0, 0, 11};
    void *source, *target;
    DWORD i, j, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    seed = 9;
    source = noise(F_BGRA, 64);
    for (i = 0; i < 4; i++) {
        for (j = 0; j < sizeof steps / sizeof *steps; j++) {
            put(formats[formats_of[i]].name);
            line(" order", j);
            target = converter(source, formats_of[i], 8, kinds[i]);
            for (k = 0; k < 6 && steps[j][k] != 0; k++) {
                copy(target, formats_of[i], steps[j][k]);
            }
            RELEASE(target);
        }
    }
    RELEASE(source);
    source = noise(F_BGRA, 64);
    for (i = 5; i < 7; i++) {
        put(formats[i].name);
        put("\r\n");
        target = converter(source, i, 1, 0);
        for (j = 0; j < 8; j++) {
            for (k = 0; k < 9; k++) {
                copy(target, i, j << 12 | j << 8 | k << 4 | 3);
            }
        }
        RELEASE(target);
        target = converter(source, i, 1, 0);
        copy(target, i, 0x00ff);
        RELEASE(target);
    }
    for (i = 1; i < 8; i++) {
        put("ordered\r\n");
        target = converter(source, F_IDX8, i, 9);
        copy(target, F_IDX8, 0x3584);
        copy(target, F_IDX8, 0x7271);
        RELEASE(target);
    }
    /* 狭い行を挟んだあとの広い行。残った誤差がどこまで消えるか */
    for (i = 0; i < 3; i++) {
        put("wake\r\n");
        source = noise(F_BGRA, 64);
        for (j = 0; j < 30; j++) {
            line(" narrow", j);
            target = converter(source, F_IDX8, 8, 7);
            copy(target, F_IDX8, j < 15 ? 0x00f0 : 0x00f1);
            copy(target, F_IDX8, (j < 15 ? 0x0100 : 0x0200) | j % 15 << 4);
            copy(target, F_IDX8, j < 15 ? 0x02f0 : 0x03f0);
            RELEASE(target);
        }
        RELEASE(source);
    }
    ExitProcess(42);
}
