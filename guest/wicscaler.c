/*
 * IWICBitmapScaler の測定: Initialize の拒み方とその順・断った後の物の状態・源の参照の数、形式と補間ごとの答える形式、大きさの上限、
 * CopyPalette の答え、CopyPixels の拒み方の表、源を後から変えたときに見える値、源がほかの変換のときの画素を書く。
 */
#include "wic.h"

#define MODES 5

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
    unsigned char pixels[64];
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

static void palette_of(const char *name, void *source, void *palette) {
    DWORD count = 0;
    if (show(name, CALL1(source, COPY_PALETTE, palette)) == 0) {
        CALL1(palette, PALETTE_COUNT, &count);
        line("  count", count);
    }
}

/* 大きさ・形式と、2x2 までの画素。 */
static void brief(void *scaler) {
    DWORD w = FILLED, h = FILLED;
    unsigned char pixels[16];
    GUID format;
    fill(pixels, 0xcc, sizeof pixels);
    show("  size", CALL2(scaler, GET_SIZE, &w, &h));
    line("  w", w);
    line("  h", h);
    show("  format", CALL1(scaler, GET_FORMAT, &format));
    put("  is=");
    put_format(&format);
    put("\r\n");
    show("  copy", CALL4(scaler, COPY_PIXELS, NULL, 8, 16, pixels));
    bytes("  pixels", pixels, sizeof pixels);
}

/* 新しい物を一度断らせ、源の参照の数と、もう一度の初期化の答えを見る。 */
static void refused(const char *name, void *given, DWORD w, DWORD h, DWORD mode, void *source) {
    void *scaler = made(NEW_SCALER);
    put(name);
    put("\r\n");
    show("  init", CALL4(scaler, INITIALIZE, given, w, h, mode));
    line("  source", references(source));
    brief(scaler);
    show("  again", CALL4(scaler, INITIALIZE, source, 2, 2, 0));
    line("  source", references(source));
    brief(scaler);
    show("  third", CALL4(scaler, INITIALIZE, source, 1, 1, 0));
    show("  null", CALL4(scaler, INITIALIZE, NULL, 0, 0, 9));
    show("  zero", CALL4(scaler, INITIALIZE, source, 0, 1, 0));
    show("  mode", CALL4(scaler, INITIALIZE, source, 1, 1, 5));
    show("  large", CALL4(scaler, INITIALIZE, source, 65536, 65536, 0));
    RELEASE(scaler);
    line("  released", references(source));
    SetLastError(MARK);
}

/* source の上に作った物: 0 は source そのもの、1 は形式 format への変換、2 は切り抜き、3〜5 は向きの変換 (そのまま・90 度・横の反転)、
 * 6 と 7 は大きさの変換、8 と 9 は写さないビットマップ (source そのものと、変換器の上)、10 は遅れて写すビットマップ。 */
#define KINDS 11
static void *transformed(DWORD kind, void *source, int format) {
    static const DWORD turns[] = {0, 1, 8};
    WICRECT rect = {0, 0, 2, 2};
    void *object = source, *under;
    if (kind == 0) {
        ADDREF(source);
    } else if (kind == 1) {
        object = made(NEW_CONVERTER);
        CALL7(object, INITIALIZE, source, &formats[format].guid, 0, NULL, 0, 0, 0);
    } else if (kind == 2) {
        object = made(NEW_CLIPPER);
        CALL2(object, INITIALIZE, source, &rect);
    } else if (kind <= 5) {
        object = made(NEW_FLIP);
        CALL2(object, INITIALIZE, source, turns[kind - 3]);
    } else if (kind <= 7) {
        object = made(NEW_SCALER);
        CALL4(object, INITIALIZE, source, 3, 3, kind == 6 ? 1 : 4);
    } else {
        under = kind == 9 ? transformed(1, source, format) : transformed(kind == 8 ? 0 : 2, source, format);
        CALL3(wic, NEW_BITMAP_SOURCE, under, kind == 10 ? 1 : 0, &object);
        RELEASE(under);
    }
    SetLastError(MARK);
    return object;
}

/* CopyPixels の拒み方の表。行は矩形、列は行の幅と大きさの組。 */
static void table(void *source, DWORD row, unsigned char *pixels) {
    static const WICRECT rects[] = {
        {0, 0, 7, 3}, {0, 0, 1, 1}, {-1, 0, 1, 1}, {0, -1, 1, 1}, {0, 0, -1, 1}, {0, 0, 1, -1}, {0, 0, 0, 1},
        {0, 0, 1, 0}, {0, 0, 0, 0}, {0, 0, 8, 1},  {7, 0, 1, 1},  {0, 3, 1, 1},  {1, 1, 6, 2},  {0, 2, 7, 2},
    };
    DWORD i, j, k;
    for (i = 0; i <= sizeof rects / sizeof *rects; i++) {
        put("  ");
        put_hex(i);
        put(" ");
        for (j = 0; j < 6; j++) {
            static const int strides[] = {-100, -1, 0, 1, 4, 100};
            DWORD stride = j == 0 ? 0 : row + (DWORD)strides[j];
            for (k = 0; k < 5; k++) {
                DWORD size = k == 0 ? 0 : k == 1 ? row - 1 : k == 2 ? stride * 2 + row - 1 : k == 3 ? stride * 2 + row : 1024;
                code(CALL4(source, COPY_PIXELS, i == 0 ? NULL : &rects[i - 1], stride, size, pixels));
            }
            put(" ");
        }
        put("\r\n");
    }
    SetLastError(MARK);
}

void entry(void) {
    static unsigned char data[512], pixels[1024];
    static const DWORD sizes[][2] = {
        {1, 0x7fffffffu}, {1, 0x80000000u}, {0x80000000u, 1}, {0xffffffffu, 1}, {1, 0xffffffffu}, {1, 0x40000000u},
        {65536, 65536},   {65535, 65535},   {65536, 32768},   {65536, 32767},   {65536, 16384},   {65536, 16383},
        {65536, 8192},    {65536, 8191},    {0, 0xffffffffu},
        {0xffffffffu, 0}, {0x80000000u, 0}, {0xffffffffu, 0xffffffffu},
    };
    static const DWORD modes[] = {
        0, 1, 2, 3, 4, 5, 6, 7, 8, 16, 31, 0x100, 0x40000000u, 0x7ffffffcu, 0x7ffffffdu, 0x7ffffffeu, 0x7fffffffu, 0x80000000u, 0x80000001u,
        0x80000002u, 0x80000003u, 0x80000004u, 0x80000005u, 0x8fffffffu, 0xbfffffffu, 0xefffffffu, 0xfffffff0u,
        0xfffffffeu, 0xffffffffu,
    };
    static const int size_formats[] = {F_BW, F_GRAY8, F_BGR24, F_BGRA, F_RGBA64};
    DWORD colors[4] = {0xff102030u, 0x80ff4020u, 0xff00ff00u, 0xffffffffu};
    void *source, *index, *palette, *got, *scaler, *middle, *held;
    WICRECT rect;
    DWORD i, j, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (i = 0; i < sizeof data; i++) {
        data[i] = (unsigned char)(i * 29 + 3 + i / 9);
    }
    palette = made(NEW_PALETTE);
    got = made(NEW_PALETTE);
    CALL2(palette, PALETTE_CUSTOM, colors, 4);

    /* 初期化の拒み方 */
    source = memory(5, 4, F_BGRA, data, 20);
    CALL4(source, SET_RESOLUTION, 0, 0x40520000, 0, 0x40590000);
    SetLastError(MARK);
    refused("null", NULL, 2, 2, 0, source);
    refused("null.zero", NULL, 0, 2, 0, source);
    refused("null.mode", NULL, 2, 2, 5, source);
    refused("width", source, 0, 2, 0, source);
    refused("height", source, 2, 0, 0, source);
    refused("mode", source, 2, 2, 5, source);
    for (i = 0; i < sizeof modes / sizeof *modes; i++) {
        scaler = made(NEW_SCALER);
        put("mode ");
        put_hex(modes[i]);
        put(" ");
        code(CALL4(scaler, INITIALIZE, source, 2, 2, modes[i]));
        put("\r\n");
        fill(pixels, 0xcc, 16);
        CALL4(scaler, COPY_PIXELS, NULL, 8, 16, pixels);
        bytes("  pixels", pixels, 16);
        RELEASE(scaler);
    }
    refused("mode.high", source, 2, 2, 0x7fffffff, source);
    refused("zero.mode", source, 0, 2, 5, source);
    refused("large", source, 65536, 65536, 0, source);
    refused("large.fant", source, 65536, 65536, 3, source);
    refused("large.mode", source, 65536, 65536, 5, source);
    for (i = 0; i < 4; i++) {
        static const DWORD slots[] = {NEW_CONVERTER, NEW_CLIPPER, NEW_FLIP, NEW_SCALER};
        middle = made(slots[i]);
        refused("empty", middle, 2, 2, 1, source);
        scaler = made(NEW_SCALER);
        show("empty.zero", CALL4(scaler, INITIALIZE, middle, 0, 2, 1));
        line("  middle", references(middle));
        RELEASE(scaler);
        scaler = made(NEW_SCALER);
        show("empty.mode", CALL4(scaler, INITIALIZE, middle, 2, 2, 7));
        CALL4(scaler, INITIALIZE, source, 2, 2, 0);
        SetLastError(MARK);
        show("empty.ready", CALL4(scaler, INITIALIZE, middle, 2, 2, 0));
        line("  middle", references(middle));
        RELEASE(scaler);
        RELEASE(middle);
        SetLastError(MARK);
    }

    /* 初期化の前の物の上に作る。行は源の種類、列は上の物の種類。 */
    for (i = 0; i < 4; i++) {
        static const DWORD slots[] = {NEW_CONVERTER, NEW_CLIPPER, NEW_FLIP, NEW_SCALER};
        middle = made(slots[i]);
        rect.x = rect.y = 0;
        rect.w = rect.h = 1;
        for (j = 0; j < 7; j++) {
            put("upon ");
            put_hex(i);
            put(" ");
            put_hex(j);
            put("\r\n");
            scaler = j < 4 ? made(slots[j]) : NULL;
            show("  init", j == 0   ? CALL7(scaler, INITIALIZE, middle, &formats[F_BGRA].guid, 0, NULL, 0, 0, 0)
                           : j == 1 ? CALL2(scaler, INITIALIZE, middle, &rect)
                           : j == 2 ? CALL2(scaler, INITIALIZE, middle, 1)
                           : j == 3 ? CALL4(scaler, INITIALIZE, middle, 1, 1, 0)
                                    : CALL3(wic, NEW_BITMAP_SOURCE, middle, j - 4, &scaler));
            line("  middle", references(middle));
            if (scaler != NULL) {
                /* 断った後の物の状態と、もう一度の初期化 */
                for (k = 0; k < 2; k++) {
                    describe("  state", scaler);
                    show("  again", j == 0   ? CALL7(scaler, INITIALIZE, source, &formats[F_BGRA].guid, 0, NULL, 0, 0, 0)
                                    : j == 1 ? CALL2(scaler, INITIALIZE, source, &rect)
                                    : j == 2 ? CALL2(scaler, INITIALIZE, source, 1)
                                             : CALL4(scaler, INITIALIZE, source, 1, 1, 0));
                    line("  middle", references(middle));
                    line("  source", references(source));
                }
                RELEASE(scaler);
                line("  released", references(middle));
                line("  source", references(source));
            }
            SetLastError(MARK);
        }
        RELEASE(middle);
        SetLastError(MARK);
    }

    /* 断った変換器と向きの変換が源に足す参照の数。行は源の種類 (最後は補間を断った大きさの変換) と、断らせた物 (変換器、三つの向き)。
     * 列は、断った後、次の源も断った後の前の源と次の源、うまく初期化した後の両方、放した後の両方。 */
    for (i = 0; i < 5 * 4; i++) {
        static const DWORD slots[] = {NEW_CONVERTER, NEW_CLIPPER, NEW_FLIP, NEW_SCALER, NEW_SCALER};
        put("turned ");
        put_hex(i);
        put("\r\n");
        for (k = 0; k < 5; k++) {
            static const DWORD turns[] = {0, 0, 1, 8};
            void *first = made(slots[i / 4]), *next = made(slots[k]);
            if (i / 4 == 4) {
                CALL4(first, INITIALIZE, source, 1, 1, 5);
            }
            if (k == 4) {
                CALL4(next, INITIALIZE, source, 1, 1, 5);
            }
            scaler = made(i % 4 == 0 ? NEW_CONVERTER : NEW_FLIP);
            put(" ");
            for (j = 0; j < 3; j++) {
                void *given = j == 0 ? first : j == 1 ? next : source;
                if (i % 4 == 0) {
                    CALL7(scaler, INITIALIZE, given, &formats[F_BGRA].guid, 0, NULL, 0, 0, 0);
                } else {
                    CALL2(scaler, INITIALIZE, given, turns[i % 4]);
                }
                put_hex(references(first));
                put(" ");
                put_hex(references(next));
                put(" ");
            }
            RELEASE(scaler);
            put_hex(references(first));
            put(" ");
            put_hex(references(next));
            put("\r\n");
            RELEASE(first);
            RELEASE(next);
        }
        SetLastError(MARK);
    }

    /* 補間かパレットを断った後の形式 */
    for (i = 0; i < 9; i++) {
        static const int from[] = {F_BGRA, 2, F_GRAY8, F_GRAY16, F_BGR565, 12, F_RGBA64, F_IDX4, F_IDX4};
        void *bits = memory(3, 2, from[i], data, 24);
        if (i == 7) {
            CALL1(bits, SET_PALETTE, palette);
            SetLastError(MARK);
        }
        put("left ");
        put_hex(i);
        put("\r\n");
        scaler = made(NEW_SCALER);
        for (j = 0; j < 4; j++) {
            static const DWORD after[] = {9, 0, 1, 9};
            GUID format;
            show("  init", j == 1   ? CALL4(scaler, INITIALIZE, bits, 0, 1, 0)
                           : j == 2 ? CALL4(scaler, INITIALIZE, bits, 65536 * 4, 65536, 0)
                                    : CALL4(scaler, INITIALIZE, bits, 2, 2, after[j]));
            fill(&format, 0xcc, 16);
            show("  format", CALL1(scaler, GET_FORMAT, &format));
            put("  is=");
            put_format(&format);
            put("\r\n");
        }
        middle = made(NEW_SCALER);
        show("  upon", CALL4(middle, INITIALIZE, scaler, 2, 2, 0));
        RELEASE(middle);
        middle = made(NEW_FLIP);
        show("  flip", CALL2(middle, INITIALIZE, scaler, 0));
        RELEASE(middle);
        show("  empty", CALL4(scaler, INITIALIZE, made(NEW_SCALER), 2, 2, 0));
        show("  format", CALL1(scaler, GET_FORMAT, &rect));
        put("  is=");
        put_format((GUID *)&rect);
        put("\r\n");
        show("  init", CALL4(scaler, INITIALIZE, source, 2, 2, 0));
        brief(scaler);
        RELEASE(scaler);
        line("  bits", RELEASE(bits));
        SetLastError(MARK);
    }

    /* 補間ごとの参照の数・照会・パレット */
    for (i = 0; i < MODES; i++) {
        for (j = 0; j < 2; j++) {
            put(j == 0 ? "ready " : "same ");
            put_hex(i);
            put("\r\n");
            scaler = made(NEW_SCALER);
            show("  init", CALL4(scaler, INITIALIZE, source, j == 0 ? 7 : 5, j == 0 ? 3 : 4, i));
            line("  source", references(source));
            describe("  now", scaler);
            line("  scaler", references(scaler));
            CALL4(scaler, COPY_PIXELS, NULL, 28, 1024, pixels);
            line("  source", references(source));
            SetLastError(MARK);
            palette_of("  palette", scaler, got);
            show("  palette.null", CALL1(scaler, COPY_PALETTE, NULL));
            show("  size.null", CALL2(scaler, GET_SIZE, NULL, &rect.x));
            show("  format.null", CALL1(scaler, GET_FORMAT, NULL));
            show("  resolution.null", CALL2(scaler, GET_RESOLUTION, NULL, NULL));
            show("  copy.null", CALL4(scaler, COPY_PIXELS, NULL, 28, 1024, NULL));
            show("  copy.null.short", CALL4(scaler, COPY_PIXELS, NULL, 1, 1, NULL));
            RELEASE(scaler);
            line("  released", references(source));
            SetLastError(MARK);
        }
    }

    /* 形式と補間 */
    for (i = 0; i < FORMATS; i++) {
        for (j = 0; j < MODES; j++) {
            GUID format;
            void *bits;
            /* 単精度の小数の形式で答える組と、色のプロファイルを使う CMYK は、kikizake の記録で確かめる。 */
            if (i == F_CMYK || (j == 3 && (i == F_GRAY16 || i == F_RGBA64))) {
                continue;
            }
            bits = memory(3, 2, (int)i, data, 24);
            if (i >= FIRST_INDEXED) {
                CALL1(bits, SET_PALETTE, palette);
            }
            fill(&format, 0xcc, 16);
            put(formats[i].name);
            put(" ");
            put_hex(j);
            put("\r\n");
            SetLastError(MARK);
            scaler = made(NEW_SCALER);
            show("  init", CALL4(scaler, INITIALIZE, bits, 4, 3, j));
            line("  source", references(bits));
            CALL1(scaler, GET_FORMAT, &format);
            put("  is=");
            put_format(&format);
            put("\r\n");
            palette_of("  palette", scaler, got);
            fill(pixels, 0xcc, 192);
            show("  copy", CALL4(scaler, COPY_PIXELS, NULL, 64, 192, pixels));
            bytes("  first", pixels, 32);
            bytes("  last", pixels + 128, 32);
            RELEASE(scaler);
            RELEASE(bits);
            SetLastError(MARK);
        }
    }

    /* 大きさの上限 */
    for (i = 0; i < sizeof size_formats / sizeof *size_formats; i++) {
        void *bits = memory(1, 1, size_formats[i], data, 8);
        put("sizes ");
        put(formats[size_formats[i]].name);
        put(" ");
        for (j = 0; j < sizeof sizes / sizeof *sizes; j++) {
            scaler = made(NEW_SCALER);
            code(CALL4(scaler, INITIALIZE, bits, sizes[j][0], sizes[j][1], 0));
            RELEASE(scaler);
        }
        put("\r\n");
        RELEASE(bits);
        SetLastError(MARK);
    }

    /* CopyPixels の拒み方。二つ目は源に書く据え付けがある間。 */
    for (i = 0; i < MODES; i++) {
        scaler = made(NEW_SCALER);
        CALL4(scaler, INITIALIZE, source, 7, 3, i);
        put("table ");
        put_hex(i);
        put("\r\n");
        table(scaler, 28, pixels);
        held = NULL;
        CALL3(source, LOCK, NULL, 2, &held);
        put("locked ");
        put_hex(i);
        put("\r\n");
        table(scaler, 28, pixels);
        SetLastError(MARK);
        copy("  copy", scaler, NULL, 28, 1024);
        RELEASE(held);
        RELEASE(scaler);
        SetLastError(MARK);
    }

    /* 源の種類ごとに、上に作った物が足す参照の数。行は源の種類と形式、列は上の物の種類。 */
    for (i = 0; i < 2 * KINDS; i++) {
        static const int to[] = {F_BGRA, F_BGR565};
        void *bits = memory(5, 4, F_BGRA, data, 20);
        void *raw = memory(5, 4, to[i % 2], data, 20);
        void *under = transformed(i / 2, i / 2 == 1 || i / 2 == 9 ? bits : raw, to[i % 2]);
        DWORD before = references(under);
        put("held ");
        put_hex(i);
        put(" ");
        for (j = 0; j < 9; j++) {
            void *top = j < 6 ? transformed(j, under, F_BGRA) : made(NEW_SCALER);
            if (j == 0) {
                RELEASE(top);
                top = made(NEW_CONVERTER);
                CALL7(top, INITIALIZE, under, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0);
            } else if (j == 8) {
                RELEASE(top);
                top = made(NEW_CONVERTER);
                CALL7(top, INITIALIZE, under, &formats[F_BGR24].guid, 9, NULL, 0, 0, 0);
            } else if (j >= 6) {
                CALL4(top, INITIALIZE, under, 3, 3, j == 6 ? 0 : 4);
            }
            put_hex(references(under) - before);
            put(" ");
            RELEASE(top);
        }
        put_hex(references(under) - before);
        put("\r\n");
        RELEASE(under);
        RELEASE(raw);
        line("  bits", RELEASE(bits));
        SetLastError(MARK);
    }

    /* 源を後から変える */
    for (i = 0; i < MODES; i++) {
        put("live ");
        put_hex(i);
        put("\r\n");
        rect.x = rect.y = 0;
        rect.w = 2;
        rect.h = 1;
        poke(source, 0xff010203u);
        scaler = made(NEW_SCALER);
        CALL4(scaler, INITIALIZE, source, 7, 3, i);
        poke(source, 0xfff0e0d0u);
        copy("  first", scaler, &rect, 28, 64);
        /* 三次の二つの補間は前に読んだ行を使い回すので、作り直す。 */
        if (i == 2 || i == 4) {
            RELEASE(scaler);
            scaler = made(NEW_SCALER);
            CALL4(scaler, INITIALIZE, source, 7, 3, i);
        }
        poke(source, 0xff405060u);
        copy("  second", scaler, &rect, 28, 64);
        rect.x = 1;
        copy("  moved", scaler, &rect, 28, 64);
        rect.x = 5;
        rect.y = 2;
        copy("  corner", scaler, &rect, 28, 64);
        CALL4(source, SET_RESOLUTION, 0, 0x40690000, 0, 0x40590000);
        describe("  dpi", scaler);
        CALL4(source, SET_RESOLUTION, 0, 0x40520000, 0, 0x40590000);
        RELEASE(scaler);
        SetLastError(MARK);
    }

    /* 源のパレット: 持たないまま初期化する、後から据える、後から変える、索引でない源が持つ */
    for (i = 0; i < MODES; i++) {
        put("palette ");
        put_hex(i);
        put("\r\n");
        index = memory(3, 2, F_IDX2, data, 1);
        scaler = made(NEW_SCALER);
        show("  mode", CALL4(scaler, INITIALIZE, index, 4, 1, 9));
        show("  zero", CALL4(scaler, INITIALIZE, index, 0, 1, i));
        show("  large", CALL4(scaler, INITIALIZE, index, 65536 * 4, 65536, i));
        show("  none", CALL4(scaler, INITIALIZE, index, 4, 1, i));
        line("  source", references(index));
        palette_of("  palette", scaler, got);
        copy("  copy", scaler, NULL, 16, 64);
        CALL1(index, SET_PALETTE, palette);
        SetLastError(MARK);
        palette_of("  set", scaler, got);
        copy("  copy", scaler, NULL, 16, 64);
        show("  again", CALL4(scaler, INITIALIZE, index, 4, 1, i));
        RELEASE(scaler);
        scaler = made(NEW_SCALER);
        show("  had", CALL4(scaler, INITIALIZE, index, 4, 1, i));
        palette_of("  palette", scaler, got);
        copy("  copy", scaler, NULL, 16, 64);
        colors[1] = 0xff778899u;
        CALL2(palette, PALETTE_CUSTOM, colors, 4);
        CALL1(index, SET_PALETTE, palette);
        SetLastError(MARK);
        copy("  changed", scaler, NULL, 16, 64);
        colors[1] = 0x80ff4020u;
        CALL2(palette, PALETTE_CUSTOM, colors, 4);
        RELEASE(scaler);
        RELEASE(index);
        CALL1(source, SET_PALETTE, palette);
        SetLastError(MARK);
        scaler = made(NEW_SCALER);
        CALL4(scaler, INITIALIZE, source, 2, 2, i);
        palette_of("  direct", scaler, got);
        RELEASE(scaler);
        SetLastError(MARK);
    }

    /* ほかの変換の上と下 */
    for (i = 0; i < 4; i++) {
        for (j = 0; j < MODES; j++) {
            void *bits = memory(5, 4, F_BGRA, data, 20);
            void *under = NULL, *top;
            CALL4(bits, SET_RESOLUTION, 0, 0x40520000, 0, 0x40590000);
            if (i == 0) {
                under = made(NEW_CONVERTER);
                CALL7(under, INITIALIZE, bits, &formats[F_BGR24].guid, 0, NULL, 0, 0, 0);
            } else if (i == 1) {
                rect.x = rect.y = 1;
                rect.w = 4;
                rect.h = 2;
                under = made(NEW_CLIPPER);
                CALL2(under, INITIALIZE, bits, &rect);
            } else if (i == 2) {
                under = made(NEW_FLIP);
                CALL2(under, INITIALIZE, bits, 1);
            } else {
                under = made(NEW_SCALER);
                CALL4(under, INITIALIZE, bits, 3, 3, 4 - j);
            }
            put("over ");
            put_hex(i);
            put(" ");
            put_hex(j);
            put("\r\n");
            SetLastError(MARK);
            scaler = made(NEW_SCALER);
            show("  init", CALL4(scaler, INITIALIZE, under, 3, 3, j));
            line("  under", references(under));
            line("  bits", references(bits));
            describe("  now", scaler);
            copy("  copy", scaler, NULL, 12, 64);
            top = made(NEW_FLIP);
            show("  flip", CALL2(top, INITIALIZE, scaler, 9));
            copy("  copy", top, NULL, 12, 64);
            RELEASE(top);
            rect.x = rect.y = rect.w = rect.h = 1;
            top = made(NEW_CLIPPER);
            show("  clip", CALL2(top, INITIALIZE, scaler, &rect));
            copy("  copy", top, NULL, 12, 64);
            RELEASE(top);
            top = NULL;
            show("  cached", CALL3(wic, NEW_BITMAP_SOURCE, scaler, 1, &top));
            copy("  copy", top, NULL, 12, 64);
            RELEASE(top);
            RELEASE(scaler);
            RELEASE(under);
            line("  bits", RELEASE(bits));
            SetLastError(MARK);
        }
    }
    RELEASE(palette);
    RELEASE(got);
    line("source", RELEASE(source));
    line("wic.last", RELEASE(wic));
    CoUninitialize();
    ExitProcess(42);
}
