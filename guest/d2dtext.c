/*
 * Direct2D の DrawGlyphRun がウィンドウの描画先に描く画素の縦断シナリオ。
 *
 * 24 x 16 画素のウィンドウの描画先へ、文字の滑らかさ・測り方・色・位置・送り幅・変換・大きさごとに 埋め込みのビットマップを持つ MS Gothic の字を描き、EndDraw の後の画素を書く。
 */
#include "d2dpaint.h"

typedef struct {
    DWORD a;
    unsigned short b;
    unsigned short c;
    unsigned char d[8];
} Iid;

IMPORT DWORD WINAPI DWriteCreateFactory(DWORD type, const Iid *iid, void **factory);

typedef struct {
    void *face;
    DWORD em;
    DWORD count;
    const unsigned short *indices;
    const float *advances;
    const void *offsets;
    DWORD sideways;
    DWORD level;
} Run;

static const Iid IID_DWRITE_FACTORY = {0xb859ee5a, 0xd838, 0x4b5b, {0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48}};

static void *writer;
static void *typeface;
static unsigned short glyphs[4];

static void load(const unsigned short *family_name) {
    static const DWORD text[4] = {'R', 'a', 'g', 'o'};
    void *collection = NULL, *family = NULL, *font = NULL;
    DWORD index = 0, found = 0;
    line("collection", SLOT(CALL2, writer, 3)(writer, (DWORD)&collection, 0));
    line("find", SLOT(CALL3, collection, 5)(collection, (DWORD)family_name, (DWORD)&index, (DWORD)&found));
    line("family", SLOT(CALL2, collection, 4)(collection, index, (DWORD)&family));
    line("font", SLOT(CALL2, family, 5)(family, 0, (DWORD)&font));
    line("face", SLOT(CALL1, font, 13)(font, (DWORD)&typeface));
    line("indices", SLOT(CALL3, typeface, 11)(typeface, (DWORD)text, 4, (DWORD)glyphs));
    release(font);
    release(family);
    release(collection);
}

static void identity_text(void) {
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
}

typedef struct {
    float x;
    float y;
} Offset;

static void *black;
static void *brush;
static DWORD measured_as;
static int clipped;

static void draw(const char *name, float em, float x, float y, const float *advances, const Offset *offsets, DWORD level) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = 2;
    run.indices = glyphs;
    run.advances = advances;
    run.offsets = offsets;
    run.level = level;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    if (clipped) {
        clip(3.4f, 4.6f, 12.6f, 9.4f, PER_PRIMITIVE);
    }
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(x), bits(y), (DWORD)&run, (DWORD)brush, measured_as);
    if (clipped) {
        unclip();
    }
    show(name, end(target));
}

static void places(void) {
    static const float steps[] = {0.25f, 0.49f, 0.5f, 0.51f, 0.75f};
    static const float spaced[][2] = {{5.25f, 6.0f}, {5.5f, 6.0f}, {5.75f, 6.0f}, {-3.0f, 0.0f}};
    static const Offset moved[][2] = {{{0.0f, 0.0f}, {0.5f, 0.0f}}, {{0.25f, 0.5f}, {-0.25f, -0.5f}}, {{0.0f, 1.5f}, {2.0f, -1.5f}}};
    DWORD i;
    draw("plain", 13.0f, 2.0f, 12.0f, NULL, NULL, 0);
    for (i = 0; i < sizeof steps / sizeof steps[0]; i++) {
        draw("x", 13.0f, 2.0f + steps[i], 12.0f, NULL, NULL, 0);
        draw("y", 13.0f, 2.0f, 12.0f + steps[i], NULL, NULL, 0);
    }
    draw("negative", 13.0f, -1.5f, 8.5f, NULL, NULL, 0);
    for (i = 0; i < sizeof spaced / sizeof spaced[0]; i++) {
        draw("advances", 13.0f, 4.0f, 12.0f, spaced[i], NULL, 0);
    }
    for (i = 0; i < sizeof moved / sizeof moved[0]; i++) {
        draw("offsets", 13.0f, 2.0f, 12.0f, NULL, moved[i], 0);
    }
    draw("rtl", 13.0f, 18.0f, 12.0f, NULL, NULL, 1);
    draw("rtl.offsets", 13.0f, 18.0f, 12.0f, NULL, moved[1], 1);
}

static void sizes(void) {
    static const float ems[] = {7.0f, 9.0f, 9.4f, 9.5f, 10.0f, 11.5f, 12.0f, 12.5f, 12.6f, 13.4f, 13.5f, 14.0f, 16.0f, 20.0f, 20.4f, 20.5f, 21.0f, 22.0f, 23.0f};
    DWORD i;
    for (i = 0; i < sizeof ems / sizeof ems[0]; i++) {
        draw("size", ems[i], 1.0f, 13.0f, NULL, NULL, 0);
    }
}

static void changed(void) {
    static const float matrices[][6] = {
        {1.0f, 0.0f, 0.0f, 1.0f, 0.5f, 0.5f},  {1.0f, 0.0f, 0.0f, 1.0f, 3.3f, -0.7f}, {2.0f, 0.0f, 0.0f, 2.0f, -4.0f, -10.0f},
        {1.5f, 0.0f, 0.0f, 1.5f, 0.0f, -5.0f}, {1.0f, 0.0f, 0.0f, 2.0f, 0.0f, -10.0f}, {-1.0f, 0.0f, 0.0f, 1.0f, 20.0f, 0.0f},
    };
    DWORD i;
    for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
        SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)matrices[i]);
        draw("transform", 13.0f, 2.0f, 12.0f, NULL, NULL, 0);
    }
    identity_text();
    SLOT(CALL2, target, TARGET_SET_DPI)(target, bits(144.0f), bits(144.0f));
    draw("dots", 8.0f, 1.0f, 8.0f, NULL, NULL, 0);
    draw("dots.shifted", 8.0f, 1.3f, 8.3f, NULL, NULL, 0);
    SLOT(CALL2, target, TARGET_SET_DPI)(target, 0, 0);
    smoothing(ALIASED);
    draw("aliased.primitive", 13.0f, 2.3f, 12.4f, NULL, NULL, 0);
    smoothing(PER_PRIMITIVE);
    clipped = 1;
    draw("clip", 13.0f, 2.0f, 12.0f, NULL, NULL, 0);
    clipped = 0;
}

/* 測り方、重なる字の半透明、グラデーションのブラシ、文字の滑らかさ。 */
static void painted(void) {
    static const float stops[][5] = {{0.0f, 1.0f, 0.0f, 0.0f, 1.0f}, {1.0f, 0.0f, 0.0f, 1.0f, 0.5f}};
    static const float ends[4] = {2.0f, 2.0f, 15.0f, 12.0f};
    static const float overlapped[2] = {2.0f, 6.0f};
    static const float places_x[] = {1.75f, 2.0f, 2.25f};
    void *collection = NULL, *gradient = NULL, *tint = solid(target, 0.9f, 0.3f, 0.1f, 0.4f);
    DWORD i;
    for (i = 0; i < 3; i++) {
        for (measured_as = 0; measured_as < 3; measured_as++) {
            draw("measuring", 13.0f, places_x[i], 12.0f, NULL, NULL, 0);
        }
    }
    measured_as = 0;
    brush = tint;
    draw("overlapped", 13.0f, 3.0f, 12.0f, overlapped, NULL, 0);
    SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops, 2, 0, 0, (DWORD)&collection);
    SLOT(CALL4, target, TARGET_CREATE_LINEAR_GRADIENT_BRUSH)(target, (DWORD)ends, 0, (DWORD)collection, (DWORD)&gradient);
    brush = gradient;
    draw("gradient", 13.0f, 2.0f, 12.0f, NULL, NULL, 0);
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 3.0f, 1.0f);
    draw("gradient.moved", 13.0f, 2.0f, 12.0f, NULL, NULL, 0);
    identity_text();
    brush = black;
    for (i = 0; i < 4; i++) {
        SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, i);
        draw("mode", 13.0f, 2.0f, 12.0f, NULL, NULL, 0);
    }
    SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, 0);
    release(gradient);
    release(collection);
    release(tint);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dtext");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    brush = black;
    load(L"MS Gothic");
    places();
    sizes();
    changed();
    painted();
    release(typeface);
    release(black);
    release(writer);
    release(target);
    target_end("d2dtext");
    ExitProcess(42);
}
