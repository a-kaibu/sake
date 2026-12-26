/*
 * 埋め込みのビットマップが無い大きさの MS Gothic の字を Direct2D の DrawGlyphRun で描くシナリオ。
 *
 * 基線の小数、大きさの小数、送り幅、ずらし、右から左、平行移動と拡大、ブラシの色と不透明度、切り抜き、多くの字の、描画先の画素を書く。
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

#define GLYPHS 5

static void *writer;
static void *typeface;
static unsigned short glyphs[GLYPHS];
static void *ink;

static void load(const unsigned short *family_name) {
    static const DWORD text[GLYPHS] = {'A', 'a', 'g', 0x3042, 0x6f22};
    void *collection = NULL, *family = NULL, *font = NULL;
    DWORD index = 0, found = 0;
    line("collection", SLOT(CALL2, writer, 3)(writer, (DWORD)&collection, 0));
    line("find", SLOT(CALL3, collection, 5)(collection, (DWORD)family_name, (DWORD)&index, (DWORD)&found));
    line("family", SLOT(CALL2, collection, 4)(collection, index, (DWORD)&family));
    line("font", SLOT(CALL2, family, 5)(family, 0, (DWORD)&font));
    line("face", SLOT(CALL1, font, 13)(font, (DWORD)&typeface));
    line("indices", SLOT(CALL3, typeface, 11)(typeface, (DWORD)text, GLYPHS, (DWORD)glyphs));
    release(font);
    release(family);
    release(collection);
}

static void one(const Run *run, float x, float y) {
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(x), bits(y), (DWORD)run, (DWORD)ink, 0);
    show("drawn", end(target));
}

static Run single(float em, const unsigned short *indices, DWORD count) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = count;
    run.indices = indices;
    return run;
}

/* 基線の小数、大きさの小数、送り幅、平行移動と拡大。 */
static void placed(void) {
    static const float places[][2] = {{1.0f, 14.0f}, {1.09f, 14.0f}, {1.3f, 14.0f}, {1.5f, 14.0f}, {1.93f, 14.0f}, {1.0f, 14.3f}, {1.0f, 14.5f}, {1.0f, 13.7f}};
    static const float ems[] = {23.0f, 24.25f, 24.5f, 24.75f, 25.5f, 26.4999f, 26.5f};
    static const float advances[2] = {11.5f, 11.5f};
    static const float moved[4] = {0.5f, 1.25f, -0.75f, -1.1f};
    DWORD i;
    Run run = single(23.0f, glyphs, 2);
    for (i = 0; i < sizeof places / sizeof places[0]; i++) {
        one(&run, places[i][0], places[i][1]);
    }
    for (i = 0; i < sizeof ems / sizeof ems[0]; i++) {
        Run sized = single(ems[i], glyphs, 2);
        one(&sized, 1.0f, 14.0f);
    }
    run.advances = advances;
    one(&run, 1.0f, 14.0f);
    one(&run, 1.25f, 14.0f);
    run.offsets = moved;
    one(&run, 2.0f, 14.0f);
    run.level = 1;
    one(&run, 23.0f, 14.0f);
    run.offsets = NULL;
    run.advances = NULL;
    one(&run, 23.0f, 14.0f);
    run.level = 0;
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.4f, 0.6f);
    one(&run, 1.0f, 14.0f);
    transform(target, 1.25f, 0.0f, 0.0f, 1.25f, 0.3f, 0.2f);
    one(&run, 1.0f, 11.0f);
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
}

/* ブラシの色と不透明度、色のある下地、切り抜き。 */
static void colored(void) {
    static const float colors[][4] = {{1.0f, 1.0f, 1.0f, 1.0f}, {0.9f, 0.3f, 0.1f, 1.0f}, {0.1f, 0.6f, 0.8f, 0.7f}, {0.5f, 0.5f, 0.5f, 0.25f}};
    static const float inside[4] = {3.5f, 2.0f, 19.0f, 12.5f};
    Run run = single(23.0f, glyphs, 2);
    DWORD i;
    for (i = 0; i < sizeof colors / sizeof colors[0]; i++) {
        release(ink);
        ink = solid(target, colors[i][0], colors[i][1], colors[i][2], colors[i][3]);
        begin(target);
        clear(target, 0.2f, 0.4f, 0.1f, 1.0f);
        SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(1.0f), bits(14.0f), (DWORD)&run, (DWORD)ink, 0);
        show("colored", end(target));
    }
    release(ink);
    ink = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    for (i = 0; i < 2; i++) {
        SLOT(CALL2, target, TARGET_PUSH_AXIS_ALIGNED_CLIP)(target, (DWORD)inside, i);
        one(&run, 1.0f, 14.0f);
        SLOT(CALL0, target, TARGET_POP_AXIS_ALIGNED_CLIP)(target);
    }
}

/* 多くの字の走査変換。 */
static void many(void) {
    static const DWORD text[] = {'B', 'G', 'Q', 'S', '&', '@', 'e', 's', '8', '0', 0x3044, 0x3046, 0x3048, 0x304a, 0x306e, 0x307e, 0x3081, 0x3089, 0x308b, 0x30d0, 0x6c38, 0x8a9e, 0x65e5, 0x672c, 0x9b31};
    static unsigned short indices[sizeof text / sizeof text[0]];
    DWORD i;
    line("indices", SLOT(CALL3, typeface, 11)(typeface, (DWORD)text, sizeof text / sizeof text[0], (DWORD)indices));
    for (i = 0; i < sizeof text / sizeof text[0]; i++) {
        Run run = single(23.0f, indices + i, 1);
        line("glyph", text[i]);
        one(&run, 1.0f, 14.0f);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dtextbig");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    ink = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    load(L"MS Gothic");
    placed();
    colored();
    many();
    release(typeface);
    release(ink);
    release(writer);
    release(target);
    target_end("d2dtextbig");
    ExitProcess(42);
}
