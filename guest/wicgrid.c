/*
 * 並べるディザ (1〜7) の全ての段の測定: 明るさ 0〜255 の 16 x 16 の升を並べた絵と、雑音の絵を、ハーフトーンのパレットと 16 ビットの
 * 形式へ変え、答えの画素から求めた一語を書く。透明度のしきい値を、パレットの無い形式ごとにも確かめる。
 */
#include "wic.h"

#define SIDE 256u

static void *wic;
static DWORD seed;
static DWORD pixels[SIDE * SIDE];
static DWORD got[SIDE * SIDE];

static DWORD next(void) {
    seed = seed * 214013u + 2531011u;
    return seed >> 16;
}

static void *made(DWORD slot) {
    void *object = NULL;
    CALL1(wic, slot, &object);
    return object;
}

static void *bitmap(DWORD w, DWORD h, DWORD format, DWORD stride) {
    void *object = NULL;
    CALL7(wic, NEW_BITMAP_MEMORY, w, h, &formats[format].guid, stride, stride * h, pixels, &object);
    SetLastError(MARK);
    return object;
}

/* 画素の語を順に混ぜた一語 (FNV-1a を語ごとに)。 */
static DWORD mixed(DWORD words) {
    DWORD hash = 0x811c9dc5u, i;
    for (i = 0; i < words; i++) {
        hash = (hash ^ got[i]) * 0x01000193u;
    }
    return hash;
}

static void convert(void *source, DWORD w, DWORD h, DWORD format, DWORD dither, DWORD kind) {
    void *converter = made(NEW_CONVERTER);
    DWORD stride = w * formats[format].bits / 8;
    HRESULT hr = CALL7(converter, INITIALIZE, source, &formats[format].guid, dither, NULL, 0, 0, kind);
    put(" ");
    put(formats[format].name);
    put(" ");
    put_hex(dither << 8 | kind);
    if (show(" hr", hr) == 0) {
        CALL4(converter, COPY_PIXELS, NULL, stride, stride * h, got);
        line("  is", mixed(stride * h / 4));
    }
    RELEASE(converter);
    SetLastError(MARK);
}

static void every(const char *name, void *source, DWORD w, DWORD h) {
    DWORD dither, kind;
    put(name);
    put("\r\n");
    for (dither = 1; dither < 8; dither++) {
        for (kind = 3; kind < 10; kind++) {
            convert(source, w, h, F_IDX8, dither, kind);
        }
    }
    for (dither = 0; dither < 9; dither++) {
        convert(source, w, h, 5, dither, 0);
        convert(source, w, h, F_BGR565, dither, 0);
    }
}

void entry(void) {
    static const DWORD highs[] = {0x3f000000u, 0x40240000u, 0x40490000u, 0x4058c000u, 0x40590000u};
    void *source;
    DWORD x, y, i, j, dither;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x += 16) {
            DWORD level = (y & 0xf0u) | x >> 4;
            level *= 0x01010101u;
            for (i = 0; i < 4; i++) {
                pixels[(y * SIDE + x) / 4 + i] = level;
            }
        }
    }
    source = bitmap(SIDE, SIDE, F_GRAY8, SIDE);
    every("levels", source, SIDE, SIDE);
    RELEASE(source);
    seed = 5;
    for (i = 0; i < 64 * 64; i++) {
        DWORD low = next(), high = next();
        pixels[i] = low | high << 16;
    }
    source = bitmap(64, 64, F_BGRA, 256);
    every("noise", source, 64, 64);
    RELEASE(source);
    /* 透明度のしきい値: 透明度が 0〜255 の一行を、パレットの無い全ての形式へ */
    for (i = 0; i < 256; i++) {
        DWORD low = next(), high = next();
        pixels[i] = ((low | high << 16) & 0xffffffu) | i << 24;
    }
    source = bitmap(256, 1, F_BGRA, 1024);
    for (i = 0; i < sizeof highs / sizeof *highs; i++) {
        line("threshold", highs[i]);
        for (j = 0; j < FIRST_INDEXED; j++) {
            if (j == F_CMYK || j == F_BGRA) {
                continue;
            }
            for (dither = 0; dither <= 8; dither += 8) {
                void *converter = made(NEW_CONVERTER);
                DWORD stride = 256 * formats[j].bits / 8;
                put(" ");
                put(formats[j].name);
                put(" ");
                put_hex(dither);
                show(" hr", CALL7(converter, INITIALIZE, source, &formats[j].guid, dither, NULL, 0, highs[i], 0));
                CALL4(converter, COPY_PIXELS, NULL, stride, stride, got);
                line("  is", mixed(stride / 4));
                if (j < 3) {
                    bytes("  all", got, stride);
                }
                RELEASE(converter);
                SetLastError(MARK);
            }
        }
    }
    RELEASE(source);
    ExitProcess(42);
}
