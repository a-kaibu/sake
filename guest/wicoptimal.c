/*
 * 絵の色から選ぶパレットの測定: IWICPalette::InitializeFromBitmap の色の数・透明の色・絵の作りごとの答えと、
 * 種類が 1 (WICBitmapPaletteTypeMedianCut) でパレットを渡さない IWICFormatConverter::Initialize の答え。
 */
#include "wic.h"

static void *wic;
static DWORD seed;
static unsigned char pixels[512 * 256 * 4];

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

/* パレットの種類と、全ての色。 */
static void state(void *palette) {
    static DWORD colors[256];
    DWORD type = FILLED, count = FILLED, actual = 0, i;
    CALL1(palette, PALETTE_TYPE, &type);
    CALL1(palette, PALETTE_COUNT, &count);
    CALL3(palette, PALETTE_COLORS, 256, colors, &actual);
    put("    type=");
    put_hex(type);
    put(" count=");
    put_hex(count);
    put("\r\n    ");
    for (i = 0; i < actual; i++) {
        put_hex(colors[i]);
    }
    put("\r\n");
    SetLastError(MARK);
}

static void choose(void *source, DWORD count, DWORD transparent) {
    void *palette = made(NEW_PALETTE);
    put("  colors ");
    put_hex(count);
    put(" ");
    put_hex(transparent);
    put("\r\n");
    if (show("    hr", CALL3(palette, PALETTE_BITMAP, source, count, transparent)) == 0) {
        state(palette);
    }
    RELEASE(palette);
    SetLastError(MARK);
}

static void every(const char *name, void *source, const DWORD *counts, DWORD length) {
    DWORD i;
    put(name);
    put("\r\n");
    line("  source", references(source));
    for (i = 0; i < length; i++) {
        choose(source, counts[i], 0);
        choose(source, counts[i], 1);
    }
    line("  source", references(source));
    RELEASE(source);
    SetLastError(MARK);
}

/* 四角の絵: 種類ごとに一画素の語を作る。 */
enum { NOISE, SLOPE, FEW, CLOSE, DEEP };
static void draw(DWORD kind, DWORD w, DWORD h, DWORD colors) {
    DWORD *at = (DWORD *)pixels, x, y;
    for (y = 0; y < h; y++) {
        for (x = 0; x < w; x++) {
            DWORD noise = next() | next() << 16;
            switch (kind) {
                case NOISE: *at++ = noise * 2 + (noise >> 30); break;
                case SLOPE: *at++ = 0xff000000u | (x * 255 / w) << 16 | (y * 255 / h) << 8 | ((x + y) * 255 / (w + h)); break;
                case FEW: *at++ = 0xff000000u | (noise % colors) * 0x010307u; break;
                case CLOSE: *at++ = 0xff204060u + (noise & 0x070707u); break;
                default: *at++ = (noise & 1 ? 0xff000000u : 0x7f000000u) | (noise >> 1 & 0x0f0f0fu) << 4; break;
            }
        }
    }
}

static void convert(void *source, DWORD format, DWORD dither, void *palette, DWORD high) {
    void *converter = made(NEW_CONVERTER), *copied = made(NEW_PALETTE);
    static unsigned char got[256];
    put("  to ");
    put(formats[format].name);
    put(" dither=");
    put_hex(dither);
    put(" threshold=");
    put_hex(high);
    put("\r\n");
    if (show("    hr", CALL7(converter, INITIALIZE, source, &formats[format].guid, dither, palette, 0, high, 1)) == 0) {
        fill(got, 0xcc, sizeof got);
        show("    copy", CALL4(converter, COPY_PIXELS, NULL, 16, 256, got));
        bytes("    is", got, 256);
        show("    palette", CALL1(converter, COPY_PALETTE, copied));
        state(copied);
    }
    RELEASE(converter);
    RELEASE(copied);
    SetLastError(MARK);
}

void entry(void) {
    static const DWORD all[] = {2, 3, 4, 5, 7, 8, 15, 16, 17, 32, 64, 128, 255, 256};
    static const DWORD some[] = {2, 16, 256};
    static const DWORD edge[] = {15, 16, 17, 18};
    static const DWORD last[] = {255, 256};
    void *source, *palette, *other;
    DWORD i, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    seed = 1;
    draw(NOISE, 64, 64, 0);
    every("noise", bitmap(64, 64, F_BGRA, 256), all, 14);
    draw(SLOPE, 64, 48, 0);
    every("slope", bitmap(64, 48, F_BGRA, 256), all, 14);
    draw(CLOSE, 40, 40, 0);
    every("close", bitmap(40, 40, F_BGRA, 160), all, 14);
    draw(DEEP, 48, 40, 0);
    every("deep", bitmap(48, 40, F_BGRA, 192), some, 3);
    draw(FEW, 32, 32, 16);
    every("few 16", bitmap(32, 32, F_BGRA, 128), edge, 4);
    draw(FEW, 32, 32, 17);
    every("few 17", bitmap(32, 32, F_BGRA, 128), edge, 4);
    draw(FEW, 64, 64, 255);
    every("few 255", bitmap(64, 64, F_BGRA, 256), last, 2);
    draw(FEW, 64, 64, 256);
    every("few 256", bitmap(64, 64, F_BGRA, 256), last, 2);
    draw(SLOPE, 512, 256, 0);
    every("large", bitmap(512, 256, F_BGRA, 2048), some, 3);
    draw(NOISE, 64, 64, 0);
    for (i = 0; i < FORMATS; i++) {
        source = bitmap(9, 7, i, 128);
        if (i >= FIRST_INDEXED) {
            every("without palette", source, some, 1);
            source = bitmap(9, 7, i, 128);
            palette = made(NEW_PALETTE);
            CALL2(palette, PALETTE_CUSTOM, &pixels[1024], 100);
            CALL1(source, SET_PALETTE, palette);
            RELEASE(palette);
        }
        every(formats[i].name, source, some, 3);
    }
    /* 源になれない物と、もう一度選ぶこと */
    palette = made(NEW_PALETTE);
    other = made(NEW_CONVERTER);
    show("unready", CALL3(palette, PALETTE_BITMAP, other, 16, 0));
    line("  references", references(other));
    CALL2(palette, PALETTE_PREDEFINED, 2, 0);
    show("unready again", CALL3(palette, PALETTE_BITMAP, other, 16, 0));
    state(palette);
    RELEASE(other);
    source = bitmap(2, 2, F_BGRA, 8);
    show("ready", CALL3(palette, PALETTE_BITMAP, source, 16, 2));
    state(palette);
    show("ready again", CALL3(palette, PALETTE_BITMAP, source, 2, 0));
    state(palette);
    RELEASE(source);
    /* 種類 1 の変換器 */
    source = bitmap(16, 16, F_BGRA, 128);
    CALL2(palette, PALETTE_PREDEFINED, 7, 0);
    for (i = FIRST_INDEXED; i < FORMATS; i++) {
        put("median\r\n");
        for (j = 0; j < 4; j++) {
            static const DWORD highs[] = {0, 0x3ff00000u, 0x40490000u, 0x40590000u};
            convert(source, i, 0, NULL, highs[j]);
            convert(source, i, 8, NULL, highs[j]);
        }
        convert(source, i, 1, NULL, 0);
        convert(source, i, 0, palette, 0);
    }
    line("source", references(source));
    ExitProcess(42);
}
