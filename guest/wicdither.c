/*
 * 色の数を減らす変換の測定: 並べるディザ (1〜7) のしきい値の並び、誤差を配るディザ (8) の画素、透明度のしきい値。
 */
#include "wic.h"

static void *wic;
static DWORD seed;
static unsigned char pixels[4096];
static unsigned char got[4096];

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

static void convert(const char *name, void *source, DWORD format, DWORD dither, void *palette, DWORD high, DWORD type, DWORD w, DWORD h) {
    void *converter = made(NEW_CONVERTER);
    DWORD stride = (w * formats[format].bits + 7) / 8;
    HRESULT hr = CALL7(converter, INITIALIZE, source, &formats[format].guid, dither, palette, 0, high, type);
    put(name);
    put(formats[format].name);
    put(" ");
    put_hex(dither);
    put(" ");
    put_hex(type);
    show(" hr", hr);
    if (hr == 0) {
        fill(got, 0xcc, stride * h);
        show("    copy", CALL4(converter, COPY_PIXELS, NULL, stride, stride * h, got));
        bytes("    is", got, stride * h);
    }
    RELEASE(converter);
    SetLastError(MARK);
}

static void noise(void) {
    DWORD i;
    for (i = 0; i < sizeof pixels; i++) {
        pixels[i] = (unsigned char)next();
    }
}

void entry(void) {
    static const DWORD deep[] = {F_GRAY8, F_GRAY16, F_BGRA, F_RGBA64, F_PBGRA};
    static const DWORD kinds[] = {3, 7, 9, 11, 12};
    static const DWORD highs[] = {0x3f000000u, 0x3ff00000u, 0x40240000u, 0x40490000u, 0x4058c000u, 0x40590000u};
    static const DWORD targets[] = {0, 1, 5, F_BGR24, F_IDX4, F_IDX8};
    void *source, *web, *clear, *own;
    DWORD i, j, k, level;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    web = made(NEW_PALETTE);
    CALL2(web, PALETTE_PREDEFINED, 7, 0);
    clear = made(NEW_PALETTE);
    CALL2(clear, PALETTE_PREDEFINED, 3, 1);
    own = made(NEW_PALETTE);
    seed = 7;
    /* 並べるディザの並び: 一色の 16 x 16 の絵を、段の決まった灰色のパレットへ */
    for (k = 1; k < 8; k++) {
        for (level = 0; level < 256; level += (k == 1 || k == 4 ? 5 : 15)) {
            fill(pixels, (unsigned char)level, 256);
            source = bitmap(16, 16, F_GRAY8, 16);
            put("level ");
            put_hex(level);
            convert(" ", source, FIRST_INDEXED, k, NULL, 0, 2, 16, 16);
            RELEASE(source);
        }
    }
    /* 雑音の絵を全ての粗い形式へ */
    for (i = 0; i < 5; i++) {
        noise();
        source = bitmap(16, 8, deep[i], 128);
        put("noise ");
        put(formats[deep[i]].name);
        put("\r\n");
        bytes("  of", pixels, 1024);
        for (k = 0; k <= 8; k++) {
            for (j = 0; j < FORMATS; j++) {
                DWORD t;
                if (j == F_CMYK || (k > 1 && k < 8 && (j != 1 && j != 5 && j < FIRST_INDEXED))) {
                    continue;
                }
                if (j < FIRST_INDEXED) {
                    if (i == 0 || i == 2 || j < 8) {
                        convert("  ", source, j, k, NULL, 0, 0, 16, 8);
                    }
                    continue;
                }
                for (t = 0; t < 5; t++) {
                    if (j == F_IDX8 || kinds[t] == 11) {
                        convert("  ", source, j, k, NULL, 0, kinds[t], 16, 8);
                    }
                }
                CALL3(own, PALETTE_BITMAP, source, 1u << formats[j].bits, 0);
                SetLastError(MARK);
                if (k == 0 || k == 8) {
                    convert("  own ", source, j, k, own, 0, 0, 16, 8);
                }
            }
        }
        RELEASE(source);
    }
    /* 透明度のしきい値: 透明度が 0〜255 の一行 */
    for (i = 0; i < 1024; i++) {
        pixels[i] = (unsigned char)(i % 4 == 3 ? i / 4 : next());
    }
    bytes("alpha", pixels, 1024);
    for (k = 0; k < 2; k++) {
        source = bitmap(256, 1, k == 0 ? F_BGRA : F_PBGRA, 1024);
        for (i = 0; i < sizeof highs / sizeof *highs; i++) {
            line("threshold", highs[i]);
            for (j = 0; j < sizeof targets / sizeof *targets; j++) {
                if (targets[j] >= FIRST_INDEXED) {
                    convert("  clear ", source, targets[j], 0, clear, highs[i], 0, 256, 1);
                    convert("  clear ", source, targets[j], 8, clear, highs[i], 0, 256, 1);
                    convert("  solid ", source, targets[j], 0, web, highs[i], 0, 256, 1);
                    convert("  halftone ", source, targets[j], 0, NULL, highs[i], 3, 256, 1);
                } else {
                    convert("  ", source, targets[j], 0, NULL, highs[i], 0, 256, 1);
                }
            }
        }
        RELEASE(source);
    }
    ExitProcess(42);
}
