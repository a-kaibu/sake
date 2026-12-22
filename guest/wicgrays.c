/*
 * windowscodecs.dll の灰色の変換の測定: 8 ビット以下の灰色どうしの段の分け方と、同じ段の灰色のパレットの索引へのそのままの写し。
 */
#include "wic.h"

static void *wic;
static unsigned char pixels[512], got[512];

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
static void convert(const char *name, void *source, DWORD w, DWORD h, DWORD format, DWORD dither, void *palette, DWORD kind) {
    void *converter = made(NEW_CONVERTER);
    HRESULT hr = CALL7(converter, INITIALIZE, source, &formats[format].guid, dither, palette, 0, 0, kind);
    put(name);
    put(formats[format].name);
    put(" ");
    put_hex(dither);
    if (show(" hr", hr) == 0) {
        fill(got, 0xcc, sizeof got);
        CALL4(converter, COPY_PIXELS, NULL, 256, 256 * h, got);
        bytes("  is", got, w * formats[format].bits / 8 + 1);
        if (h > 1) {
            bytes("    ", got + 256, w * formats[format].bits / 8 + 1);
        }
    }
    RELEASE(converter);
    SetLastError(MARK);
}

void entry(void) {
    static const DWORD grays[] = {0, 1, 2, 3};
    static const DWORD levels[] = {2, 4, 16, 256};
    static const DWORD kinds[] = {2, 10, 11, 12};
    static DWORD colors[256];
    void *source, *palette;
    DWORD i, j, k, w, dither;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < 256; i++) {
        pixels[i] = (unsigned char)i;
        pixels[256 + i] = (unsigned char)(i * 37 + 11);
    }
    /* 全ての段を、灰色の形式から灰色の形式へ */
    for (i = 0; i < 4; i++) {
        put("ramp ");
        put(formats[grays[i]].name);
        put("\r\n");
        source = bitmap(256, 2, grays[i], 256);
        for (k = 0; k < 5; k++) {
            if (grays[i] != k) {
                convert("  ", source, 256, 2, k, 0, NULL, 0);
            }
        }
        RELEASE(source);
        for (w = 1; w < 10; w++) {
            source = bitmap(w, 2, grays[i], 256);
            for (k = 0; k < 3; k++) {
                if (grays[i] != k) {
                    convert("  narrow ", source, w, 2, k, 0, NULL, 0);
                }
            }
            RELEASE(source);
        }
    }
    /* 同じビット数の索引へ */
    for (i = 0; i < 4; i++) {
        DWORD index = FIRST_INDEXED + i, count = levels[i];
        put("index ");
        put(formats[grays[i]].name);
        put("\r\n");
        source = bitmap(33, 2, grays[i], 256);
        for (dither = 0; dither < 9; dither += dither == 1 ? 7 : 1) {
            convert("  same ", source, 33, 2, index, dither, NULL, kinds[i]);
            for (j = 0; j < 5; j++) {
                for (k = 0; k < count; k++) {
                    DWORD level = (j == 1 ? count - 1 - k : k) * 255 / (count - 1);
                    colors[k] = (j == 2 && k == 1 ? 0x80000000u : 0xff000000u) | level * 0x010101u;
                }
                if (j == 3) {
                    colors[count - 1] ^= 1;
                }
                palette = made(NEW_PALETTE);
                CALL2(palette, PALETTE_CUSTOM, colors, j == 4 ? count - 1 : count);
                put("  own ");
                put_hex(j);
                convert(" ", source, 33, 2, index, dither, palette, 0);
                RELEASE(palette);
            }
            palette = made(NEW_PALETTE);
            CALL2(palette, PALETTE_PREDEFINED, kinds[i], 0);
            convert("  set ", source, 33, 2, index, dither, palette, 0);
            RELEASE(palette);
        }
        RELEASE(source);
    }
    /* 索引から、同じビット数の灰色へ */
    for (i = 0; i < 4; i++) {
        DWORD index = FIRST_INDEXED + i, count = levels[i];
        for (j = 0; j < 4; j++) {
            for (k = 0; k < count; k++) {
                DWORD level = (j == 1 ? count - 1 - k : k) * 255 / (count - 1);
                colors[k] = (j == 2 && k == 1 ? 0x80000000u : 0xff000000u) | level * 0x010101u;
            }
            if (j == 3) {
                colors[count - 1] ^= 1;
            }
            palette = made(NEW_PALETTE);
            CALL2(palette, PALETTE_CUSTOM, colors, count);
            source = bitmap(33, 2, index, 256);
            CALL1(source, SET_PALETTE, palette);
            RELEASE(palette);
            put("back ");
            put_hex(j);
            put("\r\n");
            for (dither = 0; dither < 9; dither += dither == 1 ? 7 : 1) {
                convert("  back ", source, 33, 2, grays[i], dither, NULL, 0);
            }
            RELEASE(source);
        }
    }
    ExitProcess(42);
}
