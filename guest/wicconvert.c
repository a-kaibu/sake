/*
 * IWICFormatConverter・IWICBitmapClipper・IWICBitmapFlipRotator の測定: Initialize の拒み方 (元・形式・ディザ・パレット・種類・
 * 二度目)、元とパレットの参照の数、元の画素を後から変えたときに新しい画素が見えるか、CopyPixels の拒み方、CanConvert の答えを書く。
 */
#include "wic.h"

static void *wic;

static void *made(DWORD slot) {
    void *object = NULL;
    CALL1(wic, slot, &object);
    SetLastError(MARK);
    return object;
}

static void *bitmap(DWORD w, DWORD h, int format, void *data, DWORD stride) {
    void *object = NULL;
    CALL7(wic, NEW_BITMAP_MEMORY, w, h, &formats[format].guid, stride, stride * h, data, &object);
    SetLastError(MARK);
    return object;
}

static void copy(const char *name, void *source, const WICRECT *rect, DWORD stride, DWORD size) {
    unsigned char pixels[64];
    fill(pixels, 0xcc, sizeof pixels);
    if (show(name, CALL4(source, COPY_PIXELS, rect, stride, size, pixels)) == 0) {
        bytes("  pixels", pixels, sizeof pixels);
    } else {
        line("  first", ((DWORD *)pixels)[0]);
    }
}

static void copies(void *source, DWORD stride, DWORD size) {
    WICRECT rect = {1, 1, 1, 1};
    copy("  whole", source, NULL, stride, size);
    copy("  part", source, &rect, stride, size);
    rect.w = 9;
    copy("  outside", source, &rect, stride, size);
    rect.w = 0;
    copy("  empty", source, &rect, stride, size);
    rect.x = -1;
    rect.w = 1;
    copy("  negative", source, &rect, stride, size);
    copy("  stride-1", source, NULL, stride - 1, size);
    copy("  size-1", source, NULL, stride, size - 1);
    show("  null", CALL4(source, COPY_PIXELS, NULL, stride, size, NULL));
}

static void poke(void *source, DWORD value) {
    void *held = NULL;
    DWORD size, address;
    CALL3(source, LOCK, NULL, 2, &held);
    CALL2(held, LOCK_DATA, &size, &address);
    *(DWORD *)address = value;
    RELEASE(held);
    SetLastError(MARK);
}

/* Initialize の一つの組を新しい変換器で試す。 */
static void convert(const char *name, void *source, const GUID *to, DWORD dither, void *palette, DWORD threshold_high,
                    DWORD type) {
    void *converter = made(NEW_CONVERTER);
    HRESULT hr = show(name, CALL7(converter, INITIALIZE, source, to, dither, palette, 0, threshold_high, type));
    if (hr == 0) {
        copy("  copy", converter, NULL, 8, 16);
    }
    RELEASE(converter);
    SetLastError(MARK);
}

void entry(void) {
    static unsigned char data[64];
    static const GUID other = {0x12345678, 0x1234, 0x1234, {1, 2, 3, 4, 5, 6, 7, 8}};
    DWORD colors[4] = {0xff000000u, 0xff0000ffu, 0xff00ff00u, 0xffffffffu};
    void *a, *index, *palette, *empty, *object;
    WICRECT rect;
    DWORD i, j;
    BOOL can;
    wic = factory();
    for (i = 0; i < 64; i++) {
        data[i] = (unsigned char)(i * 29 + 3);
    }
    a = bitmap(2, 2, F_BGRA, data, 8);
    index = bitmap(2, 2, F_IDX8, data, 2);
    palette = made(NEW_PALETTE);
    empty = made(NEW_PALETTE);
    CALL2(palette, PALETTE_CUSTOM, colors, 4);
    SetLastError(MARK);

    for (i = 0; i < FORMATS; i++) {
        put(formats[i].name);
        put("=");
        for (j = 0; j < FORMATS; j++) {
            object = made(NEW_CONVERTER);
            can = 7;
            put_hex((DWORD)CALL3(object, CAN_CONVERT, &formats[i].guid, &formats[j].guid, &can) | ((DWORD)can << 8));
            put(" ");
            RELEASE(object);
        }
        put("\r\n");
    }
    object = made(NEW_CONVERTER);
    can = 7;
    show("can.other", CALL3(object, CAN_CONVERT, &other, &formats[F_BGRA].guid, &can));
    line("  value", (DWORD)can);
    can = 7;
    show("can.to.other", CALL3(object, CAN_CONVERT, &formats[F_BGRA].guid, &other, &can));
    line("  value", (DWORD)can);
    show("can.null.from", CALL3(object, CAN_CONVERT, NULL, &formats[F_BGRA].guid, &can));
    show("can.null.to", CALL3(object, CAN_CONVERT, &formats[F_BGRA].guid, NULL, &can));
    show("can.null.out", CALL3(object, CAN_CONVERT, &formats[F_BGRA].guid, &formats[F_BGRA].guid, NULL));

    show("init", CALL7(object, INITIALIZE, a, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0));
    line("  source", references(a));
    show("  again", CALL7(object, INITIALIZE, a, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0));
    line("  source", references(a));
    describe("  made", object);
    copies(object, 6, 12);
    poke(a, 0x01020304);
    copy("  poked", object, NULL, 6, 12);
    CALL4(a, SET_RESOLUTION, 0, 0x40520000, 0, 0x40590000);
    SetLastError(MARK);
    describe("  resolution", object);
    show("  palette", CALL1(object, COPY_PALETTE, empty));
    line("  release", RELEASE(object));
    line("  source", references(a));

    convert("null.source", NULL, &formats[F_BGR24].guid, 0, NULL, 0, 0);
    convert("null.format", a, NULL, 0, NULL, 0, 0);
    convert("other.format", a, &other, 0, NULL, 0, 0);
    convert("same", a, &formats[F_BGRA].guid, 0, NULL, 0, 0);
    convert("type.13", a, &formats[F_BGR24].guid, 0, NULL, 0, 13);
    convert("type.8", a, &formats[F_BGR24].guid, 0, NULL, 0, 8);
    convert("threshold.50", a, &formats[F_BGR24].guid, 0, NULL, 0x40490000, 0);
    convert("threshold.negative", a, &formats[F_BGR24].guid, 0, NULL, 0xbff00000u, 0);
    convert("threshold.200", a, &formats[F_BGR24].guid, 0, NULL, 0x40690000, 0);
    convert("palette.24", a, &formats[F_BGR24].guid, 0, palette, 0, 0);
    convert("palette.24.empty", a, &formats[F_BGR24].guid, 0, empty, 0, 0);
    convert("index.none", a, &formats[F_IDX8].guid, 0, NULL, 0, 0);
    convert("index.none.median", a, &formats[F_IDX8].guid, 0, NULL, 0, 1);
    convert("index.none.bw", a, &formats[F_IDX8].guid, 0, NULL, 0, 2);
    convert("index.none.web", a, &formats[F_IDX8].guid, 0, NULL, 0, 7);
    convert("index.none.gray", a, &formats[F_IDX8].guid, 0, NULL, 0, 12);
    convert("index.none.13", a, &formats[F_IDX8].guid, 0, NULL, 0, 13);
    convert("index.empty", a, &formats[F_IDX8].guid, 0, empty, 0, 0);
    convert("index.custom", a, &formats[F_IDX8].guid, 0, palette, 0, 0);
    convert("index.custom.web", a, &formats[F_IDX8].guid, 0, palette, 0, 7);
    convert("index.custom.50", a, &formats[F_IDX8].guid, 0, palette, 0x40490000, 0);
    convert("index.same", index, &formats[F_IDX8].guid, 0, palette, 0, 0);
    convert("index.same.none", index, &formats[F_IDX8].guid, 0, NULL, 0, 0);
    convert("index.source.none", index, &formats[F_BGRA].guid, 0, NULL, 0, 0);
    CALL1(index, SET_PALETTE, palette);
    convert("index.source", index, &formats[F_BGRA].guid, 0, NULL, 0, 0);
    convert("index.source.palette", index, &formats[F_BGRA].guid, 0, palette, 0, 0);
    convert("index.small", index, &formats[F_IDX4].guid, 0, palette, 0, 0);
    for (i = 0; i <= 10; i++) {
        put("dither ");
        put_hex(i);
        put("\r\n");
        convert("  bgr24", a, &formats[F_BGR24].guid, i, NULL, 0, 0);
        convert("  bgr565", a, &formats[F_BGR565].guid, i, NULL, 0, 0);
        convert("  bw", a, &formats[F_BW].guid, i, NULL, 0, 0);
        convert("  idx8", a, &formats[F_IDX8].guid, i, palette, 0, 0);
        convert("  web", a, &formats[F_IDX8].guid, i, NULL, 0, 7);
    }

    object = made(NEW_CONVERTER);
    show("index.init", CALL7(object, INITIALIZE, a, &formats[F_IDX8].guid, 0, palette, 0, 0, 0));
    line("  palette", references(palette));
    show("  copy", CALL1(object, COPY_PALETTE, empty));
    CALL1(empty, PALETTE_COUNT, &i);
    line("  count", i);
    CALL1(empty, PALETTE_TYPE, &i);
    line("  type", i);
    CALL2(palette, PALETTE_CUSTOM, colors, 1);
    SetLastError(MARK);
    copy("  after", object, NULL, 2, 4);
    show("  copy", CALL1(object, COPY_PALETTE, empty));
    CALL1(empty, PALETTE_COUNT, &i);
    line("  count", i);
    RELEASE(object);
    object = made(NEW_CONVERTER);
    show("failed", CALL7(object, INITIALIZE, a, &other, 0, NULL, 0, 0, 0));
    line("  source", references(a));
    show("  then", CALL7(object, INITIALIZE, a, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0));
    RELEASE(object);
    SetLastError(MARK);

    rect.x = 1;
    rect.y = 0;
    rect.w = 1;
    rect.h = 2;
    object = made(NEW_CLIPPER);
    show("clip.null.source", CALL2(object, INITIALIZE, NULL, &rect));
    show("clip.null.rect", CALL2(object, INITIALIZE, a, NULL));
    line("  source", references(a));
    rect.w = 2;
    show("clip.outside", CALL2(object, INITIALIZE, a, &rect));
    rect.w = 0;
    show("clip.empty", CALL2(object, INITIALIZE, a, &rect));
    rect.w = 1;
    rect.x = -1;
    show("clip.negative", CALL2(object, INITIALIZE, a, &rect));
    rect.x = 1;
    show("clip", CALL2(object, INITIALIZE, a, &rect));
    line("  source", references(a));
    show("  again", CALL2(object, INITIALIZE, a, &rect));
    describe("  made", object);
    copy("  whole", object, NULL, 4, 8);
    copy("  size-1", object, NULL, 4, 7);
    copy("  stride-1", object, NULL, 3, 8);
    rect.x = 0;
    rect.y = 1;
    rect.h = 1;
    copy("  part", object, &rect, 4, 8);
    rect.h = 2;
    copy("  outside", object, &rect, 4, 8);
    rect.h = 0;
    copy("  empty", object, &rect, 4, 8);
    rect.h = 1;
    rect.y = -1;
    copy("  negative", object, &rect, 4, 8);
    show("  null", CALL4(object, COPY_PIXELS, NULL, 4, 8, NULL));
    show("  palette", CALL1(object, COPY_PALETTE, empty));
    RELEASE(object);
    line("  source", references(a));
    SetLastError(MARK);
    rect.x = 0;
    rect.y = 0;
    rect.w = 1;
    rect.h = 2;
    object = made(NEW_CLIPPER);
    show("clip.index", CALL2(object, INITIALIZE, index, &rect));
    show("  palette", CALL1(object, COPY_PALETTE, empty));
    RELEASE(object);

    for (i = 0; i < 16; i++) {
        object = made(NEW_FLIP);
        put("flip ");
        put_hex((i & 3) | (i & 12) << 1);
        put("\r\n");
        show("  init", CALL2(object, INITIALIZE, a, (i & 3) | (i & 12) << 1));
        copy("  whole", object, NULL, 8, 16);
        RELEASE(object);
        SetLastError(MARK);
    }
    object = made(NEW_FLIP);
    show("flip.null", CALL2(object, INITIALIZE, NULL, 1));
    show("flip", CALL2(object, INITIALIZE, a, 9));
    line("  source", references(a));
    show("  again", CALL2(object, INITIALIZE, a, 1));
    describe("  made", object);
    copies(object, 8, 16);
    poke(a, 0x0a0b0c0d);
    copy("  poked", object, NULL, 8, 16);
    RELEASE(object);
    SetLastError(MARK);
    line("palette.last", RELEASE(palette));
    RELEASE(empty);
    RELEASE(index);
    line("source.last", RELEASE(a));
    line("wic.last", RELEASE(wic));
    CoUninitialize();
    ExitProcess(42);
}
