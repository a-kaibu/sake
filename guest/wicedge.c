/*
 * WIC の細かい縁の測定: バイトの境目に無い Lock の写しと書き戻し、8 ビット未満の形式の写しの端のビット、CreateBitmapFromSource の
 * 選択ごとの写す時、索引の形式のビットマップがパレットを持たないとき、変換器が元に足す参照の数の表、IWICBitmapFlipRotator の
 * CopyPixels の拒み方の表を書く。
 */
#include "wic.h"

static void *wic;

static void *made(DWORD slot) {
    void *object = NULL;
    CALL1(wic, slot, &object);
    SetLastError(MARK);
    return object;
}

static void *memory(DWORD w, DWORD h, int format, void *data, DWORD stride) {
    void *object = NULL;
    CALL7(wic, NEW_BITMAP_MEMORY, w, h, &formats[format].guid, stride, stride * h, data, &object);
    SetLastError(MARK);
    return object;
}

static void copy(const char *name, void *source, const WICRECT *rect, DWORD stride, DWORD size) {
    unsigned char pixels[32];
    fill(pixels, 0xcc, sizeof pixels);
    show(name, CALL4(source, COPY_PIXELS, rect, stride, size, pixels));
    bytes("  pixels", pixels, sizeof pixels);
}

/* 2 バイトまでの一行の写し。幅の外のビットは、始まりがバイトの境目に無いと決まらないので落とす。 */
static void part(void *source, const WICRECT *rect, unsigned char first, unsigned char second) {
    unsigned char pixels[2];
    fill(pixels, 0xcc, sizeof pixels);
    show("part", CALL4(source, COPY_PIXELS, rect, second != 0 ? 2 : 1, second != 0 ? 2 : 1, pixels));
    if (rect->x % 8 != 0) {
        pixels[0] &= first;
        pixels[1] &= second;
    }
    bytes("  pixels", pixels, 2);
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

/* 結果の一文字: . は S_OK、i は E_INVALIDARG、o は桁あふれ、b は大きさ不足、a は据え付け中、? はほか。 */
static void code(HRESULT hr) {
    DWORD value = (DWORD)hr;
    put(value == 0             ? "."
        : value == 0x80070057u ? "i"
        : value == 0x80070216u ? "o"
        : value == 0x88982f8cu ? "b"
        : value == 0x88982f0du ? "a"
                               : "?");
}

/* CopyPixels の拒み方の表: 矩形の端 (x と w、y と h) と、行の幅と大きさ、両方が悪い組。 */
static void refusals(const char *name, void *source) {
    static const int at[] = {-1, 0, 1, 2, 3};
    static const int long_[] = {-1, 0, 1, 2, 3, 4};
    static const DWORD sizes[] = {0, 1, 2, 3, 4, 5, 6, 8, 9, 12, 16, 64};
    static unsigned char pixels[256];
    WICRECT rect;
    DWORD i, j;
    put(name);
    put("\r\n  across=");
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 6; j++) {
            rect.x = at[i];
            rect.y = 0;
            rect.w = long_[j];
            rect.h = 1;
            code(CALL4(source, COPY_PIXELS, &rect, 16, 64, pixels));
        }
        put(" ");
    }
    put("\r\n  down=");
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 6; j++) {
            rect.x = 0;
            rect.y = at[i];
            rect.w = 1;
            rect.h = long_[j];
            code(CALL4(source, COPY_PIXELS, &rect, 16, 64, pixels));
        }
        put(" ");
    }
    put("\r\n  short=");
    for (i = 0; i < 5; i++) {
        for (j = 0; j < 6; j++) {
            rect.x = at[i];
            rect.y = 0;
            rect.w = long_[j];
            rect.h = 1;
            code(CALL4(source, COPY_PIXELS, &rect, 1, 64, pixels));
            code(CALL4(source, COPY_PIXELS, &rect, 16, 1, pixels));
            code(CALL4(source, COPY_PIXELS, &rect, 16, 64, NULL));
        }
        put(" ");
    }
    put("\r\n");
    for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
        put("  stride ");
        put_hex(sizes[i]);
        put("=");
        for (j = 0; j < sizeof sizes / sizeof *sizes; j++) {
            code(CALL4(source, COPY_PIXELS, NULL, sizes[i], sizes[j] * 3, pixels));
        }
        put("\r\n");
    }
    SetLastError(MARK);
}

static void lock_stride(const char *name, void *bits) {
    void *held = NULL;
    DWORD stride = FILLED, size = FILLED, address;
    show(name, CALL3(bits, LOCK, NULL, 1, &held));
    if (held != NULL) {
        CALL1(held, LOCK_STRIDE, &stride);
        CALL2(held, LOCK_DATA, &size, &address);
        RELEASE(held);
    }
    line("  stride", stride);
    line("  bytes", size);
    SetLastError(MARK);
}

/* 失敗した Initialize の後の変換器: 元の参照の数、次の Initialize、大きさの答え。 */
static void broken(const char *name, void *source, const GUID *to, DWORD dither, void *palette, DWORD high, DWORD type) {
    void *converter = made(NEW_CONVERTER);
    DWORD base = references(source), w = FILLED, h = FILLED;
    show(name, CALL7(converter, INITIALIZE, source, to, dither, palette, 0, high, type));
    line("  references", references(source) - base);
    show("  size", CALL2(converter, GET_SIZE, &w, &h));
    show("  again", CALL7(converter, INITIALIZE, source, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0));
    line("  references", references(source) - base);
    RELEASE(converter);
    SetLastError(MARK);
}

static void bit_lock(void *bits, int x, int w, DWORD flags) {
    WICRECT rect = {0, 0, 0, 2};
    void *held = NULL;
    DWORD size = 0, address = 0, stride = 0, i;
    rect.x = x;
    rect.w = w;
    put("bit.lock ");
    put_hex((DWORD)x);
    put(" ");
    put_hex((DWORD)w);
    put(" ");
    put_hex(flags);
    put("\r\n");
    if (show("  lock", CALL3(bits, LOCK, &rect, flags, &held)) != 0) {
        return;
    }
    CALL1(held, LOCK_STRIDE, &stride);
    CALL2(held, LOCK_DATA, &size, &address);
    line("  stride", stride);
    line("  bytes", size);
    if (flags & 1) {
        /* 矩形の外のビットは決まらないので、行ごとに矩形の幅だけ書く。 */
        for (i = 0; i < 2; i++) {
            unsigned char row[4];
            int at;
            fill(row, 0, 4);
            for (at = 0; at < w; at++) {
                row[at / 8] |= (unsigned char)(((unsigned char *)address)[i * stride + (DWORD)at / 8] & (0x80 >> at % 8));
            }
            bytes("  row", row, 4);
        }
    }
    if (flags & 2) {
        for (i = 0; i < size; i++) {
            ((unsigned char *)address)[i] = 0xa5;
        }
    }
    line("  release", RELEASE(held));
    SetLastError(MARK);
    copy("  after", bits, NULL, 3, 9);
}

void entry(void) {
    static unsigned char data[64];
    static const DWORD options[] = {4, 5, 6, 0x10, 0x10000000u, 0x10000002u, 0x20000001u, 0x40000002u, 0x80000001u};
    static const DWORD turns[] = {0, 1, 2, 8, 16, 9};
    DWORD colors[4] = {0xff000000u, 0xff0000ffu, 0xff00ff00u, 0xffffffffu};
    void *a, *b, *c, *palette, *object, *held;
    WICRECT rect;
    DWORD i, j, k, base;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < 64; i++) {
        data[i] = (unsigned char)(i * 29 + 3);
    }
    for (i = 0; i < sizeof options / sizeof *options; i++) {
        object = FILL;
        put_hex(options[i]);
        if (show(" option", CALL5(wic, NEW_BITMAP, 1, 1, &formats[F_BGRA].guid, options[i], &object)) == 0) {
            RELEASE(object);
            SetLastError(MARK);
        }
    }

    a = memory(20, 3, F_BW, data, 3);
    copy("bw", a, NULL, 3, 9);
    for (i = 0; i < 9; i++) {
        rect.x = (int)i;
        rect.y = 1;
        rect.w = 7;
        rect.h = 1;
        part(a, &rect, 0xfe, 0);
        rect.w = 10;
        part(a, &rect, 0xff, 0xc0);
    }
    bit_lock(a, 3, 4, 1);
    bit_lock(a, 3, 4, 3);
    bit_lock(a, 5, 9, 3);
    bit_lock(a, 1, 19, 2);
    bit_lock(a, 8, 3, 3);
    bit_lock(a, 0, 13, 3);
    rect.x = 3;
    rect.y = 0;
    rect.w = 4;
    rect.h = 1;
    show("bw.lock", CALL3(a, LOCK, &rect, 2, &held));
    copy("bw.locked", a, NULL, 3, 9);
    show("bw.resolution", CALL4(a, SET_RESOLUTION, 0, 0, 0, 0));
    palette = made(NEW_PALETTE);
    CALL2(palette, PALETTE_CUSTOM, colors, 4);
    show("bw.palette", CALL1(a, SET_PALETTE, palette));
    RELEASE(held);
    RELEASE(a);
    SetLastError(MARK);
    a = memory(5, 2, F_IDX4, data, 3);
    for (i = 0; i < 4; i++) {
        rect.x = (int)i;
        rect.y = 0;
        rect.w = 2;
        rect.h = 2;
        copy("idx4.part", a, &rect, 1, 2);
    }

    /* 索引の形式がパレットを持たないとき */
    show("index.memory", CALL1(a, COPY_PALETTE, palette));
    CALL1(palette, PALETTE_COUNT, &i);
    line("  count", i);
    b = NULL;
    show("index.source", CALL3(wic, NEW_BITMAP_SOURCE, a, 2, &b));
    if (b != NULL) {
        show("  palette", CALL1(b, COPY_PALETTE, palette));
        RELEASE(b);
        SetLastError(MARK);
    }
    CALL5(wic, NEW_BITMAP, 5, 2, &formats[F_IDX4].guid, 2, &b);
    SetLastError(MARK);
    show("index.create", CALL1(b, COPY_PALETTE, palette));
    object = made(NEW_CONVERTER);
    show("  convert", CALL7(object, INITIALIZE, b, &formats[F_BGRA].guid, 0, NULL, 0, 0, 0));
    copy("  copy", object, NULL, 20, 40);
    RELEASE(object);
    RELEASE(b);
    CALL2(palette, PALETTE_CUSTOM, colors, 4);
    CALL1(a, SET_PALETTE, palette);
    SetLastError(MARK);
    b = NULL;
    show("index.source", CALL3(wic, NEW_BITMAP_SOURCE, a, 2, &b));
    CALL1(b, COPY_PALETTE, palette);
    CALL1(palette, PALETTE_COUNT, &i);
    line("  count", i);
    RELEASE(b);
    SetLastError(MARK);
    show("index.rect", CALL6(wic, NEW_BITMAP_RECT, a, 1, 0, 2, 2, &b));
    show("  palette", CALL1(b, COPY_PALETTE, palette));
    CALL1(palette, PALETTE_COUNT, &i);
    line("  count", i);
    copy("  copy", b, NULL, 1, 2);
    RELEASE(b);
    RELEASE(a);

    /* 写す時 */
    a = memory(2, 2, F_BGRA, data, 8);
    CALL4(a, SET_RESOLUTION, 0, 0x40520000, 0, 0x40590000);
    SetLastError(MARK);
    for (i = 0; i < 3; i++) {
        put("cache ");
        put_hex(i);
        put("\r\n");
        poke(a, 0x100 + i);
        CALL3(wic, NEW_BITMAP_SOURCE, a, i, &b);
        SetLastError(MARK);
        describe("  made", b);
        rect.x = rect.y = 0;
        rect.w = rect.h = 1;
        poke(a, 0x200 + i);
        copy("  one", b, &rect, 4, 4);
        poke(a, 0x300 + i);
        copy("  whole", b, NULL, 8, 16);
        poke(a, 0x400 + i);
        copy("  again", b, NULL, 8, 16);
        line("  source", references(a));
        held = NULL;
        show("  lock", CALL3(b, LOCK, NULL, 1, &held));
        if (held != NULL) {
            RELEASE(held);
        }
        line("  source", references(a));
        RELEASE(b);
        SetLastError(MARK);
    }
    object = made(NEW_CONVERTER);
    CALL7(object, INITIALIZE, a, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0);
    SetLastError(MARK);
    for (i = 0; i < 3; i++) {
        b = NULL;
        put("converted ");
        put_hex(i);
        put("\r\n");
        poke(a, 0x500 + i);
        show("  make", CALL3(wic, NEW_BITMAP_SOURCE, object, i, &b));
        line("  same", b == object);
        line("  converter", references(object));
        poke(a, 0x600 + i);
        if (b != NULL) {
            describe("  made", b);
            copy("  copy", b, NULL, 6, 12);
            RELEASE(b);
            SetLastError(MARK);
        }
    }
    show("converted.rect", CALL6(wic, NEW_BITMAP_RECT, object, 1, 0, 1, 2, &b));
    describe("  made", b);
    copy("  copy", b, NULL, 3, 6);
    RELEASE(b);
    c = NULL;
    show("converted.beyond", CALL6(wic, NEW_BITMAP_RECT, object, 1, 1, 0xffffffffu, 0xffffffffu, &c));
    if (c != NULL) {
        describe("  made", c);
        RELEASE(c);
    }
    RELEASE(object);
    SetLastError(MARK);

    /* 変換器が元に足す参照の数 */
    for (i = 0; i < FORMATS; i++) {
        b = memory(1, 1, (int)i, data, 8);
        if (i >= FIRST_INDEXED) {
            CALL1(b, SET_PALETTE, palette);
        }
        base = references(b);
        put(formats[i].name);
        put("=");
        for (j = 0; j < FORMATS; j++) {
            if ((i == F_CMYK) != (j == F_CMYK)) {
                continue;
            }
            object = made(NEW_CONVERTER);
            if (CALL7(object, INITIALIZE, b, &formats[j].guid, 0, j >= FIRST_INDEXED ? palette : NULL, 0, 0, 0) != 0) {
                put("x");
            } else {
                put_byte((unsigned char)(references(b) - base));
            }
            RELEASE(object);
        }
        put(" ");
        put_byte((unsigned char)references(b));
        put("\r\n");
        RELEASE(b);
    }
    SetLastError(MARK);
    for (i = 0; i < 6; i++) {
        object = made(NEW_FLIP);
        base = references(a);
        CALL2(object, INITIALIZE, a, turns[i]);
        put_hex(turns[i]);
        line(" flip.references", references(a) - base);
        RELEASE(object);
    }
    RELEASE(a);

    /* 写しの拒み方: 3x2 の元 */
    a = memory(3, 2, F_BGR24, data, 9);
    refusals("bitmap", a);
    for (k = 0; k < 6; k++) {
        object = made(NEW_FLIP);
        CALL2(object, INITIALIZE, a, turns[k]);
        put_hex(turns[k]);
        refusals(" flip", object);
        copy("  stride7", object, NULL, 7, 21);
        RELEASE(object);
        SetLastError(MARK);
    }
    object = made(NEW_CLIPPER);
    rect.x = rect.y = 0;
    rect.w = 3;
    rect.h = 2;
    CALL2(object, INITIALIZE, a, &rect);
    refusals("clipper", object);
    RELEASE(object);
    b = memory(5, 4, F_BGR24, data, 16);
    object = made(NEW_CLIPPER);
    rect.x = rect.y = 1;
    CALL2(object, INITIALIZE, b, &rect);
    refusals("clipper.inner", object);
    RELEASE(object);
    RELEASE(b);
    object = made(NEW_CONVERTER);
    CALL7(object, INITIALIZE, a, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0);
    refusals("converter.same", object);
    RELEASE(object);
    object = made(NEW_CONVERTER);
    CALL7(object, INITIALIZE, a, &formats[F_BGRA].guid, 0, NULL, 0, 0, 0);
    refusals("converter", object);
    b = NULL;
    CALL3(wic, NEW_BITMAP_SOURCE, object, 0, &b);
    refusals("view", b);
    lock_stride("view.lock", b);
    CALL3(b, LOCK, NULL, 2, &held);
    refusals("view.locked", b);
    RELEASE(held);
    RELEASE(b);
    RELEASE(object);
    object = made(NEW_CONVERTER);
    CALL7(object, INITIALIZE, a, &formats[F_BGR565].guid, 0, NULL, 0, 0, 0);
    CALL3(wic, NEW_BITMAP_SOURCE, object, 0, &b);
    lock_stride("view.lock.bgr565", b);
    RELEASE(b);
    RELEASE(object);
    object = NULL;
    CALL3(wic, NEW_BITMAP_SOURCE, a, 1, &object);
    refusals("demand", object);
    lock_stride("demand.lock", object);
    RELEASE(object);
    held = NULL;
    CALL3(a, LOCK, NULL, 2, &held);
    refusals("locked", a);
    b = FILL;
    show("locked.source", CALL3(wic, NEW_BITMAP_SOURCE, a, 2, &b));
    line("  out", placed(b));
    RELEASE(held);
    RELEASE(a);
    SetLastError(MARK);

    /* 行の幅 */
    a = memory(3, 2, F_BGRA, data, 12);
    lock_stride("stride.12", a);
    RELEASE(a);
    a = memory(3, 2, F_BGRA, data, 13);
    lock_stride("stride.13", a);
    CALL3(wic, NEW_BITMAP_SOURCE, a, 2, &b);
    lock_stride("  source", b);
    RELEASE(b);
    RELEASE(a);
    a = memory(3, 2, F_BGR24, data, 24);
    lock_stride("stride.24", a);
    CALL3(wic, NEW_BITMAP_SOURCE, a, 2, &b);
    lock_stride("  source", b);
    RELEASE(b);
    CALL6(wic, NEW_BITMAP_RECT, a, 0, 0, 1, 1, &b);
    lock_stride("  rect", b);
    RELEASE(b);

    /* 切り出しの矩形の端 */
    for (i = 0; i < 5; i++) {
        static const DWORD across[5] = {0x7ffffffeu, 0x7fffffffu, 0x80000000u, 0xfffffffeu, 0xffffffffu};
        for (j = 0; j < 2; j++) {
            b = NULL;
            put_hex(j);
            put(" ");
            put_hex(across[i]);
            show(" rect", CALL6(wic, NEW_BITMAP_RECT, a, j, j, across[i], 1, &b));
            if (b != NULL) {
                DWORD w = 0, h = 0;
                CALL2(b, GET_SIZE, &w, &h);
                line("  w", w);
                RELEASE(b);
            }
            SetLastError(MARK);
        }
    }

    /* 失敗した変換器 */
    {
        static const GUID other = {0x12345678, 0x1234, 0x1234, {1, 2, 3, 4, 5, 6, 7, 8}};
        broken("broken.format", a, &other, 0, NULL, 0, 0);
        broken("broken.dither", a, &formats[F_BGRA].guid, 9, NULL, 0, 0);
        broken("broken.type", a, &formats[F_BGRA].guid, 0, NULL, 0, 13);
        broken("broken.threshold", a, &formats[F_BGRA].guid, 0, NULL, 0xbff00000u, 0);
        broken("broken.palette", a, &formats[F_IDX8].guid, 0, NULL, 0, 0);
        broken("broken.bw", a, &formats[F_BW].guid, 1, NULL, 0, 0);
        broken("broken.all", a, &other, 9, NULL, 0xbff00000u, 13);
        broken("broken.format.dither", a, &other, 9, NULL, 0, 0);
        broken("broken.dither.palette", a, &formats[F_IDX8].guid, 9, NULL, 0, 0);
        broken("same.dither", a, &formats[F_BGR24].guid, 9, NULL, 0, 0);
        broken("same.type", a, &formats[F_BGR24].guid, 0, NULL, 0, 13);
        b = memory(2, 2, F_IDX8, data, 2);
        broken("broken.source.dither", b, &formats[F_BGRA].guid, 9, NULL, 0, 0);
        broken("broken.source.palette", b, &formats[F_IDX4].guid, 0, NULL, 0, 0);
        broken("broken.source.format", b, &other, 0, NULL, 0, 0);
        broken("broken.source", b, &formats[F_BGRA].guid, 0, NULL, 0, 0);
        RELEASE(b);
    }

    /* 初めて読んだときに写す範囲: 一画素だけ読んでから、同じ行の別の画素と次の行を変える */
    b = NULL;
    CALL1(wic, NEW_CONVERTER, &object);
    CALL7(object, INITIALIZE, a, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0);
    for (i = 0; i < 2; i++) {
        CALL3(wic, NEW_BITMAP_SOURCE, i == 0 ? a : object, 1, &b);
        rect.x = rect.y = 0;
        rect.w = rect.h = 1;
        SetLastError(MARK);
        copy("demand.one", b, &rect, 3, 3);
        line("  source", references(i == 0 ? a : object));
        CALL3(a, LOCK, NULL, 2, &held);
        CALL2(held, LOCK_DATA, &j, &base);
        for (k = 0; k < j; k++) {
            ((unsigned char *)base)[k] ^= 0xff;
        }
        RELEASE(held);
        SetLastError(MARK);
        copy("demand.rest", b, NULL, 9, 18);
        line("  source", references(i == 0 ? a : object));
        RELEASE(b);
    }
    /* 大きな絵で、初めて読んだときに写す範囲 */
    {
        void *big = NULL;
        CALL5(wic, NEW_BITMAP, 300, 500, &formats[F_BGRA].guid, 2, &big);
        CALL3(wic, NEW_BITMAP_SOURCE, big, 1, &b);
        rect.x = 10;
        rect.y = 100;
        SetLastError(MARK);
        copy("big.one", b, &rect, 4, 4);
        line("  source", references(big));
        CALL3(big, LOCK, NULL, 2, &held);
        CALL2(held, LOCK_DATA, &j, &base);
        for (k = 0; k < 500; k++) {
            *(DWORD *)(base + k * 1200) = k + 1;
        }
        RELEASE(held);
        SetLastError(MARK);
        rect.x = 0;
        k = 0;
        for (i = 0; i < 500; i++) {
            DWORD pixel = 0;
            rect.y = (int)i;
            CALL4(b, COPY_PIXELS, &rect, 4, 4, &pixel);
            if ((pixel != 0) != k) {
                k = pixel != 0;
                line("  row", i);
            }
        }
        line("  source", references(big));
        RELEASE(b);
        RELEASE(big);
        SetLastError(MARK);
    }
    b = NULL;
    CALL3(wic, NEW_BITMAP_SOURCE, object, 0, &b);
    SetLastError(MARK);
    held = NULL;
    show("wrap.lock.write", CALL3(b, LOCK, NULL, 2, &held));
    if (held != NULL) {
        CALL2(held, LOCK_DATA, &j, &base);
        *(DWORD *)base = 0x44332211;
        RELEASE(held);
    }
    line("  converter", references(object));
    SetLastError(MARK);
    copy("  copy", b, NULL, 9, 18);
    copy("  object", object, NULL, 9, 18);
    RELEASE(b);
    RELEASE(object);
    RELEASE(a);
    RELEASE(palette);
    line("wic.last", RELEASE(wic));
    CoUninitialize();
    ExitProcess(42);
}
