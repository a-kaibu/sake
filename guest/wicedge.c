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

static void poke(void *source, DWORD value) {
    void *held = NULL;
    DWORD size, address;
    CALL3(source, LOCK, NULL, 2, &held);
    CALL2(held, LOCK_DATA, &size, &address);
    *(DWORD *)address = value;
    RELEASE(held);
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
        bytes("  data", (void *)address, size);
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
    static const int xs[] = {-1, 0, 1, 2, 3};
    static const int ws[] = {-1, 0, 1, 2, 3, 4};
    static const DWORD turns[] = {0, 1, 2, 8, 16, 9};
    static const DWORD sizes[] = {0, 1, 2, 3, 4, 5, 6, 8, 9, 12, 16, 64};
    DWORD colors[4] = {0xff000000u, 0xff0000ffu, 0xff00ff00u, 0xffffffffu};
    void *a, *b, *c, *palette, *object, *held;
    WICRECT rect;
    DWORD i, j, k, base;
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
        copy("bw.part", a, &rect, 1, 1);
        rect.w = 10;
        copy("bw.part.wide", a, &rect, 2, 2);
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
        rect.w = 1;
        copy("idx4.one", a, &rect, 1, 2);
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

    /* 向きを変えた写しの拒み方: 3x2 の元、行の幅と大きさ */
    a = memory(3, 2, F_BGR24, data, 9);
    for (k = 0; k < 6; k++) {
        object = made(NEW_FLIP);
        CALL2(object, INITIALIZE, a, turns[k]);
        for (i = 0; i < 5; i++) {
            for (j = 0; j < 6; j++) {
                unsigned char pixels[64];
                rect.x = xs[i];
                rect.y = 0;
                rect.w = ws[j];
                rect.h = 1;
                put(j == 0 ? "\r\nrect.x " : " ");
                put_hex((DWORD)CALL4(object, COPY_PIXELS, &rect, 16, 64, pixels));
                rect.y = xs[i];
                rect.x = 0;
                rect.h = ws[j];
                rect.w = 1;
                put(" ");
                put_hex((DWORD)CALL4(object, COPY_PIXELS, &rect, 16, 64, pixels));
            }
        }
        for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
            put("\r\nstride ");
            put_hex(sizes[i]);
            for (j = 0; j < sizeof sizes / sizeof *sizes; j++) {
                unsigned char pixels[256];
                put(" ");
                put_hex((DWORD)CALL4(object, COPY_PIXELS, NULL, sizes[i], sizes[j] * 3, pixels));
            }
        }
        put("\r\n");
        copy("flip.stride", object, NULL, 7, 21);
        RELEASE(object);
        SetLastError(MARK);
    }
    RELEASE(a);
    RELEASE(palette);
    line("wic.last", RELEASE(wic));
    CoUninitialize();
    ExitProcess(42);
}
