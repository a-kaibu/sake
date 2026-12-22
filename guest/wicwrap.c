/*
 * CreateBitmapFromSource が返す物の測定: ビットマップ・その据え付け・変換器の上の遅延の三つの選択について、IID の表、もう一度
 * CreateBitmapFromSource に渡したときに同じ物か、据え付けの重なり、解像度とパレットの据え方と元への伝わり方、変えた画素の行き先を
 * 書く。
 */
#include "wic.h"

static void *wic;

static void *made(DWORD slot) {
    void *object = NULL;
    CALL1(wic, slot, &object);
    SetLastError(MARK);
    return object;
}

static void copy(const char *name, void *source) {
    unsigned char pixels[16];
    fill(pixels, 0xcc, sizeof pixels);
    show(name, CALL4(source, COPY_PIXELS, NULL, 8, 16, pixels));
    bytes("  pixels", pixels, sizeof pixels);
}

/* x の解像度の上の語。 */
static void high(const char *name, void *source) {
    DWORD dpi[4] = {0, 0, 0, 0};
    CALL2(source, GET_RESOLUTION, &dpi[0], &dpi[2]);
    line(name, dpi[1]);
}

static void palette_of(const char *name, void *source, void *palette) {
    DWORD count = 0;
    if (show(name, CALL1(source, COPY_PALETTE, palette)) == 0) {
        CALL1(palette, PALETTE_COUNT, &count);
        line("  count", count);
    }
}

/* source から作った選択 option の物を調べる。under は画素の元のビットマップ。 */
static void study(const char *name, void *source, void *under, DWORD option) {
    DWORD colors[2] = {0xff000000u, 0xff0000ffu};
    void *object = NULL, *again, *first = NULL, *second, *palette = made(NEW_PALETTE), *got = made(NEW_PALETTE);
    DWORD i, j, size = 0, address = 0;
    put(name);
    put(" ");
    put_hex(option);
    put("\r\n");
    CALL2(palette, PALETTE_CUSTOM, colors, 2);
    SetLastError(MARK);
    show("made", CALL3(wic, NEW_BITMAP_SOURCE, source, option, &object));
    ask("faces", object);
    for (i = 0; i < 3; i++) {
        again = NULL;
        show("again", CALL3(wic, NEW_BITMAP_SOURCE, object, i, &again));
        line("  same", again == object);
        line("  references", references(object));
        copy("  copy", again);
        line("  references", references(object));
        RELEASE(again);
        SetLastError(MARK);
    }
    for (i = 1; i <= 2; i++) {
        for (j = 1; j <= 2; j++) {
            second = NULL;
            show("first", CALL3(object, LOCK, NULL, i, &first));
            show("  then", CALL3(object, LOCK, NULL, j, &second));
            copy("  copy", object);
            if (second != NULL) {
                RELEASE(second);
            }
            RELEASE(first);
            SetLastError(MARK);
        }
    }
    high("resolution", object);
    CALL4(under, SET_RESOLUTION, 0, 0x40590000, 0, 0x40590000);
    high("  under", object);
    show("  set", CALL4(object, SET_RESOLUTION, 0, 0x40520000, 0, 0x40590000));
    high("  now", object);
    high("  source", source);
    CALL4(under, SET_RESOLUTION, 0, 0, 0, 0);
    high("  last", object);
    SetLastError(MARK);
    palette_of("palette", object, got);
    show("  set", CALL1(object, SET_PALETTE, palette));
    palette_of("  now", object, got);
    palette_of("  source", source, got);
    show("write", CALL3(object, LOCK, NULL, 3, &first));
    CALL2(first, LOCK_DATA, &size, &address);
    line("  bytes", size);
    line("  was", *(DWORD *)address);
    *(DWORD *)address = 0x44332211;
    line("  references", references(object));
    line("  release", RELEASE(first));
    SetLastError(MARK);
    copy("  copy", object);
    copy("  source", source);
    show("  lock", CALL3(object, LOCK, NULL, 1, &first));
    CALL2(first, LOCK_DATA, &size, &address);
    line("  was", *(DWORD *)address);
    line("  object", RELEASE(object));
    line("  lock", RELEASE(first));
    RELEASE(palette);
    RELEASE(got);
    line("source", references(source));
    SetLastError(MARK);
}

void entry(void) {
    static unsigned char data[16];
    void *bits = NULL, *converter, *clipper, *held = NULL, *index = NULL, *palette;
    WICRECT rect = {0, 0, 2, 2};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < 3; i++) {
        DWORD j;
        for (j = 0; j < 16; j++) {
            data[j] = (unsigned char)(j * 29 + 3);
        }
        CALL7(wic, NEW_BITMAP_MEMORY, 2, 2, &formats[F_BGRA].guid, 8, 16, data, &bits);
        SetLastError(MARK);
        if (i == 0) {
            ask("bitmap", bits);
            show("lock", CALL3(bits, LOCK, NULL, 1, &held));
            ask("  lock", held);
            show("  size.null", CALL2(held, LOCK_SIZE, NULL, &j));
            show("  stride.null", CALL1(held, LOCK_STRIDE, NULL));
            show("  data.null", CALL2(held, LOCK_DATA, NULL, &j));
            show("  data.null", CALL2(held, LOCK_DATA, &j, NULL));
            show("  format.null", CALL1(held, LOCK_FORMAT, NULL));
            RELEASE(held);
            SetLastError(MARK);
        }
        study("bitmap", bits, bits, i);
        converter = made(NEW_CONVERTER);
        CALL7(converter, INITIALIZE, bits, &formats[F_BGRA].guid, 0, NULL, 0, 0, 0);
        study("same", converter, bits, i);
        RELEASE(converter);
        converter = made(NEW_CONVERTER);
        CALL7(converter, INITIALIZE, bits, &formats[F_PBGRA].guid, 0, NULL, 0, 0, 0);
        study("converter", converter, bits, i);
        RELEASE(converter);
        clipper = made(NEW_CLIPPER);
        CALL2(clipper, INITIALIZE, bits, &rect);
        study("clipper", clipper, bits, i);
        RELEASE(clipper);
        line("bits", RELEASE(bits));
        SetLastError(MARK);
    }

    /* 索引の形式の元がパレットを持たないとき */
    palette = made(NEW_PALETTE);
    for (i = 0; i < 3; i++) {
        void *object = NULL;
        CALL7(wic, NEW_BITMAP_MEMORY, 2, 2, &formats[F_IDX8].guid, 2, 4, data, &index);
        clipper = made(NEW_CLIPPER);
        CALL2(clipper, INITIALIZE, index, &rect);
        SetLastError(MARK);
        show("index", CALL3(wic, NEW_BITMAP_SOURCE, clipper, i, &object));
        if (object != NULL) {
            palette_of("  palette", object, palette);
            copy("  copy", object);
            RELEASE(object);
        }
        RELEASE(clipper);
        RELEASE(index);
        SetLastError(MARK);
    }

    /* 索引でない形式の元のパレットと、読む前に変えた元の解像度 */
    {
        DWORD colors[2] = {0xff000000u, 0xff0000ffu};
        void *object = NULL;
        CALL2(palette, PALETTE_CUSTOM, colors, 2);
        CALL7(wic, NEW_BITMAP_MEMORY, 2, 2, &formats[F_BGRA].guid, 8, 16, data, &bits);
        CALL1(bits, SET_PALETTE, palette);
        SetLastError(MARK);
        for (i = 1; i <= 3; i++) {
            object = NULL;
            CALL4(bits, SET_RESOLUTION, 0, 0x40520000, 0, 0x40520000);
            if (i == 3) {
                CALL6(wic, NEW_BITMAP_RECT, bits, 0, 0, 1, 1, &object);
            } else {
                CALL3(wic, NEW_BITMAP_SOURCE, bits, i, &object);
            }
            put("kept ");
            put_hex(i);
            put("\r\n");
            CALL4(bits, SET_RESOLUTION, 0, 0x40590000, 0, 0x40590000);
            SetLastError(MARK);
            high("  resolution", object);
            palette_of("  palette", object, palette);
            line("  source", references(bits));
            CALL2(palette, PALETTE_CUSTOM, colors, 2);
            show("  set", CALL1(object, SET_PALETTE, palette));
            show("  resolution", CALL4(object, SET_RESOLUTION, 0, 0, 0, 0));
            line("  source", references(bits));
            RELEASE(object);
            SetLastError(MARK);
        }
        for (i = 0; i < 5; i++) {
            DWORD size = 0;
            CALL4(bits, SET_RESOLUTION, 0, 0x40520000, 0, 0x40520000);
            CALL3(wic, NEW_BITMAP_SOURCE, bits, 1, &object);
            SetLastError(MARK);
            put("asked ");
            put_hex(i);
            put("\r\n");
            if (i == 0) {
                CALL2(object, GET_SIZE, &size, &size);
            } else if (i == 1) {
                high("  resolution", object);
            } else if (i == 2) {
                show("  palette", CALL1(object, COPY_PALETTE, palette));
            } else if (i == 3) {
                show("  set", CALL1(object, SET_PALETTE, palette));
            } else {
                show("  set", CALL4(object, SET_RESOLUTION, 0, 0, 0, 0));
            }
            line("  source", references(bits));
            CALL4(bits, SET_RESOLUTION, 0, 0x40590000, 0, 0x40590000);
            high("  resolution", object);
            line("  source", references(bits));
            RELEASE(object);
            SetLastError(MARK);
        }
        RELEASE(bits);
    }

    /* 変換器が答えるパレット */
    {
        DWORD colors[4] = {0xff000000u, 0xff0000ffu, 0xff00ff00u, 0xffffffffu};
        static const int to[] = {F_BGRA, F_GRAY8, F_IDX8, F_IDX4};
        void *other = made(NEW_PALETTE), *got = made(NEW_PALETTE);
        CALL2(palette, PALETTE_CUSTOM, colors, 3);
        CALL2(other, PALETTE_CUSTOM, colors, 4);
        CALL7(wic, NEW_BITMAP_MEMORY, 2, 2, &formats[F_IDX8].guid, 2, 4, data, &index);
        CALL1(index, SET_PALETTE, palette);
        for (i = 0; i < 4; i++) {
            void *given[2];
            DWORD j;
            given[0] = NULL;
            given[1] = other;
            for (j = 0; j < 2; j++) {
                converter = made(NEW_CONVERTER);
                put(formats[to[i]].name);
                put(j == 0 ? " none\r\n" : " given\r\n");
                show("  init", CALL7(converter, INITIALIZE, index, &formats[to[i]].guid, 0, given[j], 0, 0, 0));
                palette_of("  palette", converter, got);
                line("  held", references(other));
                RELEASE(converter);
            }
        }
        /* 元のパレットを変換器の後で変える */
        converter = made(NEW_CONVERTER);
        CALL7(converter, INITIALIZE, index, &formats[F_BGRA].guid, 0, NULL, 0, 0, 0);
        colors[0] = 0xff112233u;
        colors[1] = 0xff445566u;
        colors[2] = 0xff778899u;
        CALL2(palette, PALETTE_CUSTOM, colors, 3);
        CALL1(index, SET_PALETTE, palette);
        SetLastError(MARK);
        copy("changed", converter);
        RELEASE(converter);
        RELEASE(index);
        RELEASE(other);
        RELEASE(got);
        SetLastError(MARK);
    }
    RELEASE(palette);
    line("wic.last", RELEASE(wic));
    CoUninitialize();
    ExitProcess(42);
}
