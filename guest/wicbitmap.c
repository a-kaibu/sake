/*
 * IWICBitmap の測定: CreateBitmap・CreateBitmapFromMemory・CreateBitmapFromSource・CreateBitmapFromSourceRect の引数の拒み方、
 * 作ってすぐの画素と解像度、形式ごとの Lock の行の幅、Lock の矩形・旗・重なり、Lock を持ったままの Release、CopyPixels の
 * 拒み方、パレットと解像度の据え方、元の参照の数を書く。
 */
#include "wic.h"

static void *wic;

static void *bitmap(DWORD w, DWORD h, int format) {
    void *made = FILL;
    CALL5(wic, NEW_BITMAP, w, h, &formats[format].guid, 2, &made);
    SetLastError(MARK);
    return made;
}

static void create(const char *name, DWORD w, DWORD h, const GUID *format, DWORD option) {
    void *made = FILL;
    HRESULT hr = show(name, CALL5(wic, NEW_BITMAP, w, h, format, option, &made));
    line("  out", placed(made));
    if (hr == 0) {
        line("  references", references(made));
        RELEASE(made);
    }
    SetLastError(MARK);
}

static void memory(const char *name, DWORD w, DWORD h, int format, DWORD stride, DWORD size, void *data) {
    void *made = FILL;
    HRESULT hr = show(name, CALL7(wic, NEW_BITMAP_MEMORY, w, h, &formats[format].guid, stride, size, data, &made));
    line("  out", placed(made));
    if (hr == 0) {
        RELEASE(made);
    }
    SetLastError(MARK);
}

static void lock(const char *name, void *bits, int x, int y, int w, int h, DWORD flags, DWORD base,
                 DWORD format_bits) {
    WICRECT rect = {x, y, w, h};
    void *held = FILL;
    if (show(name, CALL3(bits, LOCK, &rect, flags, &held)) == 0) {
        DWORD size = FILLED, data = FILLED, stride = FILLED, lw = FILLED, lh = FILLED;
        line("  references", references(held));
        line("  bitmap", references(bits));
        show("  size", CALL2(held, LOCK_SIZE, &lw, &lh));
        line("  w", lw);
        line("  h", lh);
        show("  stride", CALL1(held, LOCK_STRIDE, &stride));
        line("  value", stride);
        show("  data", CALL2(held, LOCK_DATA, &size, &data));
        line("  bytes", size);
        /* バイトの境目に無い矩形は別の区画なので、場所は決まらない。 */
        if (x % 8 == 0 || format_bits >= 8) {
            line("  offset", data - base);
        } else {
            line("  apart", data - base >= stride * 3);
        }
        line("  release", RELEASE(held));
        SetLastError(MARK);
    } else {
        line("  out", placed(held));
    }
}

static DWORD base_of(void *bits) {
    void *held = NULL;
    DWORD size, data = 0;
    if (CALL3(bits, LOCK, NULL, 1, &held) == 0) {
        CALL2(held, LOCK_DATA, &size, &data);
        RELEASE(held);
    }
    SetLastError(MARK);
    return data;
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

void entry(void) {
    static unsigned char data[64];
    static const GUID any = WIC_FORMAT(0);
    static const GUID other = {0x12345678, 0x1234, 0x1234, {1, 2, 3, 4, 5, 6, 7, 8}};
    static const GUID zero = {0, 0, 0, {0, 0, 0, 0, 0, 0, 0, 0}};
    WICRECT rect;
    void *a, *b, *held, *second, *palette;
    DWORD i, base, size, address;
    DWORD colors[3] = {0xff102030u, 0x80405060u, 0xffffffffu};
    GUID format;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < 64; i++) {
        data[i] = (unsigned char)(i * 7 + 1);
    }

    create("option0", 3, 2, &formats[F_BGRA].guid, 0);
    create("option1", 3, 2, &formats[F_BGRA].guid, 1);
    create("option2", 3, 2, &formats[F_BGRA].guid, 2);
    create("option3", 3, 2, &formats[F_BGRA].guid, 3);
    create("option0x7fffffff", 3, 2, &formats[F_BGRA].guid, 0x7fffffff);
    create("option.sub", 3, 2, &formats[F_BGRA].guid, 0x10000001u);
    create("w0", 0, 2, &formats[F_BGRA].guid, 2);
    create("h0", 3, 0, &formats[F_BGRA].guid, 2);
    create("huge", 0x40000000u, 1, &formats[F_BGRA].guid, 2);
    create("huge.both", 0x10000, 0x10000, &formats[F_BGRA].guid, 2);
    create("format.other", 3, 2, &other, 2);
    create("format.any", 3, 2, &any, 2);
    create("format.zero", 3, 2, &zero, 2);
    show("out.null", CALL5(wic, NEW_BITMAP, 3, 2, &formats[F_BGRA].guid, 2, NULL));

    memory("memory", 3, 2, F_BGRA, 12, 24, data);
    memory("memory.size-1", 3, 2, F_BGRA, 12, 23, data);
    memory("memory.stride11", 3, 2, F_BGRA, 11, 24, data);
    memory("memory.stride16", 3, 2, F_BGRA, 16, 28, data);
    memory("memory.stride16-1", 3, 2, F_BGRA, 16, 27, data);
    memory("memory.stride13", 3, 2, F_BGRA, 13, 32, data);
    memory("memory.null", 3, 2, F_BGRA, 12, 24, NULL);
    memory("memory.w0", 0, 2, F_BGRA, 12, 24, data);
    memory("memory.h0", 3, 0, F_BGRA, 12, 24, data);
    memory("memory.stride0", 3, 1, F_BGRA, 0, 24, data);
    memory("memory.size0", 3, 1, F_BGRA, 12, 0, data);
    memory("memory.bw", 9, 2, F_BW, 2, 4, data);
    memory("memory.bw.stride1", 9, 2, F_BW, 1, 4, data);

    a = bitmap(3, 2, F_BGRA);
    describe("new", a);
    copy("new.copy", a, NULL, 12, 24);
    show("resolution.set", CALL4(a, SET_RESOLUTION, 0, 0x40520000, 0, 0x40590000));
    describe("resolution", a);
    show("resolution.negative", CALL4(a, SET_RESOLUTION, 0, 0xc0520000u, 0, 0));
    describe("resolution.now", a);
    show("size.null.w", CALL2(a, GET_SIZE, NULL, &size));
    show("size.null.h", CALL2(a, GET_SIZE, &size, NULL));
    show("format.get.null", CALL1(a, GET_FORMAT, NULL));
    show("resolution.get.null", CALL2(a, GET_RESOLUTION, NULL, data));
    RELEASE(a);

    for (i = 0; i < FORMATS; i++) {
        void *made = bitmap(5, 3, (int)i);
        DWORD stride = FILLED;
        size = FILLED;
        put(formats[i].name);
        put("\r\n");
        if (CALL3(made, LOCK, NULL, 1, &held) == 0) {
            fill(&format, 0xcc, 16);
            CALL1(held, LOCK_STRIDE, &stride);
            CALL2(held, LOCK_DATA, &size, &address);
            CALL1(held, LOCK_FORMAT, &format);
            line("  stride", stride);
            line("  bytes", size);
            line("  same", same_guid(&format, &formats[i].guid));
            line("  aligned", address & 7);
            RELEASE(held);
        }
        RELEASE(made);
    }
    SetLastError(MARK);

    a = bitmap(5, 3, F_BGRA);
    base = base_of(a);
    lock("lock.whole", a, 0, 0, 5, 3, 1, base, 32);
    lock("lock.part", a, 1, 1, 2, 2, 1, base, 32);
    lock("lock.last", a, 4, 2, 1, 1, 1, base, 32);
    lock("lock.write", a, 1, 1, 2, 2, 2, base, 32);
    lock("lock.both", a, 1, 1, 2, 2, 3, base, 32);
    lock("lock.none", a, 0, 0, 5, 3, 0, base, 32);
    lock("lock.flag4", a, 0, 0, 5, 3, 4, base, 32);
    lock("lock.flag5", a, 0, 0, 5, 3, 5, base, 32);
    lock("lock.outside", a, 3, 0, 3, 3, 1, base, 32);
    lock("lock.negative", a, -1, 0, 3, 3, 1, base, 32);
    lock("lock.empty", a, 1, 1, 0, 1, 1, base, 32);
    lock("lock.zero", a, 0, 0, 0, 0, 1, base, 32);
    lock("lock.negative.w", a, 1, 1, -1, 1, 1, base, 32);
    show("lock.null", CALL3(a, LOCK, NULL, 1, NULL));
    RELEASE(a);
    a = bitmap(20, 3, F_BW);
    base = base_of(a);
    lock("bw.byte", a, 8, 1, 4, 1, 1, base, 1);
    lock("bw.bit", a, 3, 1, 4, 1, 1, base, 1);
    lock("bw.end", a, 16, 1, 4, 2, 1, base, 1);
    RELEASE(a);

    a = bitmap(2, 2, F_BGRA);
    for (i = 0; i < 9; i++) {
        DWORD first = i / 3 + 1, then = i % 3 + 1;
        held = second = FILL;
        put("pair ");
        put_hex(first);
        put(" ");
        put_hex(then);
        put("\r\n");
        show("  first", CALL3(a, LOCK, NULL, first, &held));
        show("  then", CALL3(a, LOCK, NULL, then, &second));
        copy("  copy", a, NULL, 8, 16);
        if (placed(second) == 1) {
            RELEASE(second);
        }
        RELEASE(held);
        SetLastError(MARK);
    }
    rect.x = 0;
    rect.y = 0;
    rect.w = 1;
    rect.h = 1;
    show("disjoint.first", CALL3(a, LOCK, &rect, 2, &held));
    rect.x = 1;
    second = FILL;
    show("disjoint.then", CALL3(a, LOCK, &rect, 2, &second));
    if (placed(second) == 1) {
        RELEASE(second);
    }
    CALL2(held, LOCK_DATA, &size, &address);
    *(DWORD *)address = 0x11223344;
    show("disjoint.palette", CALL1(a, SET_PALETTE, NULL));
    RELEASE(held);
    copy("written", a, NULL, 8, 16);
    held = NULL;
    show("alive.lock", CALL3(a, LOCK, NULL, 3, &held));
    line("alive.release", RELEASE(a));
    CALL2(held, LOCK_DATA, &size, &address);
    line("alive.pixel", *(DWORD *)address);
    line("alive.last", RELEASE(held));

    CALL7(wic, NEW_BITMAP_MEMORY, 3, 2, &formats[F_BGRA].guid, 12, 24, data, &a);
    SetLastError(MARK);
    describe("from.memory", a);
    copy("copy.whole", a, NULL, 12, 24);
    copy("copy.wide", a, NULL, 20, 32);
    copy("copy.wide-1", a, NULL, 20, 31);
    copy("copy.stride11", a, NULL, 11, 24);
    copy("copy.stride13", a, NULL, 13, 25);
    copy("copy.size23", a, NULL, 12, 23);
    rect.x = 1;
    rect.y = 1;
    rect.w = 2;
    rect.h = 1;
    copy("copy.part", a, &rect, 8, 8);
    rect.w = 3;
    copy("copy.outside", a, &rect, 12, 24);
    rect.w = 0;
    copy("copy.empty", a, &rect, 12, 24);
    rect.w = rect.h = rect.x = rect.y = 0;
    copy("copy.zero", a, &rect, 12, 24);
    rect.x = -1;
    rect.w = 1;
    rect.h = 1;
    copy("copy.negative", a, &rect, 12, 24);
    show("copy.null", CALL4(a, COPY_PIXELS, NULL, 12, 24, NULL));

    b = FILL;
    show("source.none", CALL3(wic, NEW_BITMAP_SOURCE, a, 0, &b));
    line("  source", references(a));
    line("  same", a == b);
    line("  references", references(b));
    CALL3(a, LOCK, NULL, 2, &held);
    CALL2(held, LOCK_DATA, &size, &address);
    *(DWORD *)address = 0x55667788;
    RELEASE(held);
    SetLastError(MARK);
    copy("  copy", b, NULL, 12, 24);
    line("  release", RELEASE(b));
    line("  source", references(a));
    b = FILL;
    show("source.demand", CALL3(wic, NEW_BITMAP_SOURCE, a, 1, &b));
    line("  source", references(a));
    line("  same", a == b);
    CALL3(a, LOCK, NULL, 2, &held);
    CALL2(held, LOCK_DATA, &size, &address);
    *(DWORD *)address = 0x99aabbcc;
    RELEASE(held);
    SetLastError(MARK);
    copy("  copy", b, NULL, 12, 24);
    line("  release", RELEASE(b));
    line("  source", references(a));
    b = FILL;
    show("source.load", CALL3(wic, NEW_BITMAP_SOURCE, a, 2, &b));
    line("  source", references(a));
    CALL3(a, LOCK, NULL, 2, &held);
    CALL2(held, LOCK_DATA, &size, &address);
    *(DWORD *)address = 0xddeeff00u;
    RELEASE(held);
    SetLastError(MARK);
    copy("  copy", b, NULL, 12, 24);
    line("  release", RELEASE(b));
    b = FILL;
    show("source.option3", CALL3(wic, NEW_BITMAP_SOURCE, a, 3, &b));
    line("  out", placed(b));
    show("source.null", CALL3(wic, NEW_BITMAP_SOURCE, NULL, 2, &b));
    show("source.out", CALL3(wic, NEW_BITMAP_SOURCE, a, 2, NULL));

    b = FILL;
    show("rect", CALL6(wic, NEW_BITMAP_RECT, a, 1, 0, 2, 2, &b));
    line("  source", references(a));
    describe("  made", b);
    copy("  copy", b, NULL, 8, 16);
    RELEASE(b);
    SetLastError(MARK);
    b = FILL;
    show("rect.outside", CALL6(wic, NEW_BITMAP_RECT, a, 1, 0, 3, 2, &b));
    line("  out", placed(b));
    if (placed(b) == 1) {
        describe("  made", b);
        copy("  copy", b, NULL, 12, 24);
        RELEASE(b);
        SetLastError(MARK);
    }
    b = FILL;
    show("rect.beyond", CALL6(wic, NEW_BITMAP_RECT, a, 3, 0, 1, 1, &b));
    line("  out", placed(b));
    b = FILL;
    show("rect.empty", CALL6(wic, NEW_BITMAP_RECT, a, 0, 0, 0, 1, &b));
    line("  out", placed(b));
    show("rect.null", CALL6(wic, NEW_BITMAP_RECT, NULL, 0, 0, 1, 1, &b));
    show("rect.out", CALL6(wic, NEW_BITMAP_RECT, a, 0, 0, 1, 1, NULL));

    palette = NULL;
    CALL1(wic, NEW_PALETTE, &palette);
    SetLastError(MARK);
    show("palette.none", CALL1(a, COPY_PALETTE, palette));
    show("palette.null", CALL1(a, COPY_PALETTE, NULL));
    show("palette.uninitialized", CALL1(a, SET_PALETTE, palette));
    show("palette.custom", CALL2(palette, PALETTE_CUSTOM, colors, 3));
    show("palette.set", CALL1(a, SET_PALETTE, palette));
    line("  references", references(palette));
    show("palette.copy", CALL1(a, COPY_PALETTE, palette));
    b = bitmap(3, 1, F_IDX8);
    show("index.copy", CALL1(b, COPY_PALETTE, palette));
    show("index.set", CALL1(b, SET_PALETTE, palette));
    show("index.change", CALL2(palette, PALETTE_CUSTOM, colors, 1));
    show("index.copy", CALL1(b, COPY_PALETTE, palette));
    CALL1(palette, PALETTE_COUNT, &size);
    line("  count", size);
    CALL1(palette, PALETTE_TYPE, &size);
    line("  type", size);
    show("index.null", CALL1(b, SET_PALETTE, NULL));
    RELEASE(b);
    RELEASE(palette);
    line("bitmap.last", RELEASE(a));
    line("wic.last", RELEASE(wic));
    CoUninitialize();
    ExitProcess(42);
}
