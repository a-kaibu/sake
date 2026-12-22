/*
 * IWICPalette の測定: 初期化する前の答え、InitializeCustom・InitializePredefined・InitializeFromPalette・InitializeFromBitmap の
 * 拒み方と、種類・色の数・白黒・灰色・透明の答え、GetColors の切り詰めを書く。
 */
#include "wic.h"

static void *wic;

static void state(const char *name, void *palette) {
    static DWORD colors[256];
    DWORD type = FILLED, count = FILLED, bw = FILLED, gray = FILLED, alpha = FILLED, actual = FILLED, i, hash = 0;
    put(name);
    put("\r\n");
    show("  type", CALL1(palette, PALETTE_TYPE, &type));
    line("  is", type);
    show("  count", CALL1(palette, PALETTE_COUNT, &count));
    line("  is", count);
    show("  bw", CALL1(palette, PALETTE_BW, &bw));
    line("  is", bw);
    show("  gray", CALL1(palette, PALETTE_GRAY, &gray));
    line("  is", gray);
    show("  alpha", CALL1(palette, PALETTE_ALPHA, &alpha));
    line("  is", alpha);
    show("  colors", CALL3(palette, PALETTE_COLORS, 256, colors, &actual));
    line("  actual", actual);
    if (actual <= 256) {
        for (i = 0; i < actual; i++) {
            hash = hash * 31 + colors[i];
        }
        line("  hash", hash);
        line("  first", actual > 0 ? colors[0] : 0);
        line("  last", actual > 0 ? colors[actual - 1] : 0);
    }
}

static void custom(const char *name, void *palette, DWORD *colors, DWORD count) {
    show(name, CALL2(palette, PALETTE_CUSTOM, colors, count));
    state(name, palette);
}

void entry(void) {
    static DWORD many[257];
    DWORD bw[2] = {0xff000000u, 0xffffffffu};
    DWORD wb[2] = {0xffffffffu, 0xff000000u};
    DWORD gray[3] = {0xff101010u, 0xff808080u, 0xfff0f0f0u};
    DWORD clear[2] = {0xff000000u, 0x00ffffffu};
    DWORD color[3] = {0xff102030u, 0x80405060u, 0xffffffffu};
    DWORD got[4], actual;
    void *palette = NULL, *other = NULL, *bitmap = NULL;
    DWORD type, transparent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    CALL1(wic, NEW_PALETTE, &palette);
    CALL1(wic, NEW_PALETTE, &other);
    SetLastError(MARK);
    state("new", palette);
    show("from.new", CALL1(palette, PALETTE_PALETTE, other));
    custom("bw", palette, bw, 2);
    custom("wb", palette, wb, 2);
    custom("gray", palette, gray, 3);
    custom("clear", palette, clear, 2);
    custom("color", palette, color, 3);
    custom("one", palette, bw, 1);
    custom("zero", palette, bw, 0);
    custom("null", palette, NULL, 2);
    custom("null0", palette, NULL, 0);
    custom("many", palette, many, 256);
    custom("many+1", palette, many, 257);
    custom("color.again", palette, color, 3);
    fill(got, 0xcc, 16);
    actual = FILLED;
    show("get2", CALL3(palette, PALETTE_COLORS, 2, got, &actual));
    line("  actual", actual);
    bytes("  got", got, 16);
    fill(got, 0xcc, 16);
    actual = FILLED;
    show("get4", CALL3(palette, PALETTE_COLORS, 4, got, &actual));
    line("  actual", actual);
    bytes("  got", got, 16);
    show("get0", CALL3(palette, PALETTE_COLORS, 0, got, &actual));
    line("  actual", actual);
    show("get.null", CALL3(palette, PALETTE_COLORS, 3, NULL, &actual));
    line("  actual", actual);
    show("get.null0", CALL3(palette, PALETTE_COLORS, 0, NULL, &actual));
    line("  actual", actual);
    show("get.actual", CALL3(palette, PALETTE_COLORS, 3, got, NULL));
    show("type.null", CALL1(palette, PALETTE_TYPE, NULL));
    show("count.null", CALL1(palette, PALETTE_COUNT, NULL));
    show("bw.null", CALL1(palette, PALETTE_BW, NULL));
    show("gray.null", CALL1(palette, PALETTE_GRAY, NULL));
    show("alpha.null", CALL1(palette, PALETTE_ALPHA, NULL));
    show("from.null", CALL1(palette, PALETTE_PALETTE, NULL));
    show("from.self", CALL1(palette, PALETTE_PALETTE, palette));
    state("from.self", palette);
    for (type = 0; type <= 14; type++) {
        for (transparent = 0; transparent < 2; transparent++) {
            put("predefined ");
            put_hex(type);
            put(" ");
            put_hex(transparent);
            put("\r\n");
            if (show("  hr", CALL2(palette, PALETTE_PREDEFINED, type, transparent)) == 0) {
                state("  state", palette);
            }
        }
    }
    show("transparent2", CALL2(palette, PALETTE_PREDEFINED, 3, 2));
    state("transparent2", palette);
    show("other.from", CALL1(other, PALETTE_PALETTE, palette));
    state("other", other);
    show("failed", CALL2(palette, PALETTE_PREDEFINED, 0, 0));
    state("failed", palette);

    CALL5(wic, NEW_BITMAP, 2, 2, &formats[F_BGRA].guid, 2, &bitmap);
    SetLastError(MARK);
    show("bitmap.null", CALL3(palette, PALETTE_BITMAP, NULL, 16, 0));
    show("bitmap.count0", CALL3(palette, PALETTE_BITMAP, bitmap, 0, 0));
    show("bitmap.count1", CALL3(palette, PALETTE_BITMAP, bitmap, 1, 0));
    show("bitmap.count257", CALL3(palette, PALETTE_BITMAP, bitmap, 257, 0));
    /* パレットを持つ物が写して渡すパレットの種類と色 */
    CALL2(palette, PALETTE_PREDEFINED, 7, 1);
    CALL1(bitmap, SET_PALETTE, palette);
    SetLastError(MARK);
    show("carried.bitmap", CALL1(bitmap, COPY_PALETTE, other));
    state("carried.bitmap", other);
    for (type = 0; type <= 13; type++) {
        void *converter = NULL;
        CALL1(wic, NEW_CONVERTER, &converter);
        SetLastError(MARK);
        put("converted ");
        put_hex(type);
        put("\r\n");
        if (type != 1) {
            HRESULT hr = show("  null", CALL7(converter, INITIALIZE, bitmap, &formats[F_IDX8].guid, 0, NULL, 0, 0, type));
            if (hr == 0) {
                show("  copy", CALL1(converter, COPY_PALETTE, other));
                state("  palette", other);
            }
        }
        RELEASE(converter);
        CALL1(wic, NEW_CONVERTER, &converter);
        SetLastError(MARK);
        if (show("  given", CALL7(converter, INITIALIZE, bitmap, &formats[F_IDX4].guid, 0, palette, 0, 0, type)) == 0) {
            line("  references", references(palette));
            show("  copy", CALL1(converter, COPY_PALETTE, other));
            CALL1(other, PALETTE_TYPE, &transparent);
            line("  type", transparent);
            CALL1(other, PALETTE_COUNT, &transparent);
            line("  count", transparent);
        }
        RELEASE(converter);
        SetLastError(MARK);
    }
    /* 色が形式より多い決まったパレットと、色が形式より多い渡したパレット */
    for (type = F_IDX4 - 2; type <= F_IDX8; type++) {
        DWORD kind;
        put(formats[type].name);
        put("\r\n");
        for (kind = 2; kind <= 12; kind++) {
            void *converter = NULL;
            unsigned char pixels[4] = {0, 0, 0, 0};
            CALL1(wic, NEW_CONVERTER, &converter);
            SetLastError(MARK);
            put("  ");
            put_hex(kind);
            if (show(" null", CALL7(converter, INITIALIZE, bitmap, &formats[type].guid, 0, NULL, 0, 0, kind)) == 0) {
                CALL1(converter, COPY_PALETTE, other);
                CALL1(other, PALETTE_COUNT, &transparent);
                line("  count", transparent);
                CALL1(other, PALETTE_TYPE, &transparent);
                line("  type", transparent);
                show("  copy", CALL4(converter, COPY_PIXELS, NULL, 2, 4, pixels));
                bytes("  pixels", pixels, 4);
            }
            RELEASE(converter);
        }
    }
    SetLastError(MARK);
    RELEASE(bitmap);
    RELEASE(other);
    line("palette.last", RELEASE(palette));
    line("wic.last", RELEASE(wic));
    CoUninitialize();
    ExitProcess(42);
}
