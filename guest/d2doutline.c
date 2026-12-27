/*
 * Direct2D の字の描き方 6 (DWRITE_RENDERING_MODE_OUTLINE) の DrawGlyphRun の画素と、同じ字の GetGlyphRunOutline の道を
 * FillGeometry で塗った画素を並べて書くゲスト。
 *
 * MS Gothic の字を二つの大きさで描く。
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

static void *black;


typedef HRESULT(WINAPI *OUTLINEFN)(void *self, DWORD em, const unsigned short *glyphs, const float *advances, const void *offsets, DWORD count, DWORD sideways, DWORD right_to_left, void *sink);

static void *params;
static void *red;

static void drawn(float em, DWORD first, void *brush) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = 2;
    run.indices = glyphs + first;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(1.0f), bits(15.0f), (DWORD)&run, (DWORD)brush, 0);
    show("drawn", end(target));
}

/* 90 画素の字を、原点を 16 分の 1 画素ずつずらして描く。 */
static void shifted(DWORD step) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(90.0f);
    run.count = 1;
    run.indices = glyphs;
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, (DWORD)params);
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(1.0f + (float)(int)step / 16.0f), bits(15.0f + (float)(int)step / 16.0f), (DWORD)&run, (DWORD)black, 0);
    show("drawn", end(target));
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, 0);
}

static void filled(float em, DWORD first, void *brush) {
    void *path = NULL, *sink = NULL;
    line("path", SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&path));
    line("open", SLOT(CALL1, path, PATH_OPEN)(path, (DWORD)&sink));
    line("outline", (DWORD)SLOT(OUTLINEFN, typeface, 14)(typeface, bits(em), glyphs + first, NULL, NULL, 2, 0, 0, sink));
    line("close", SLOT(CALL0, sink, SINK_CLOSE)(sink));
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 1.0f, 15.0f);
    SLOT(CALL3, target, TARGET_FILL_GEOMETRY)(target, (DWORD)path, (DWORD)brush, 0);
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
    show("filled", end(target));
    release(sink);
    release(path);
}

static void both(float em, DWORD first, void *brush) {
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, (DWORD)params);
    drawn(em, first, brush);
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, 0);
    filled(em, first, brush);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2doutline");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    red = solid(target, 0.9f, 0.3f, 0.1f, 0.7f);
    load(L"MS Gothic");
    line("create", SLOT(CALL6, writer, 12)(writer, bits(1.8f), bits(0.5f), bits(1.0f), 1, 6, (DWORD)&params));
    if (params) {
        void *opaque = solid(target, 0.9f, 0.3f, 0.1f, 1.0f);
        void *faint = solid(target, 0.0f, 0.0f, 0.0f, 0.7f);
        both(23.0f, 0, red);
        both(23.0f, 0, opaque);
        both(23.0f, 0, faint);
        both(23.0f, 2, black);
        both(23.0f, 2, opaque);
        both(90.0f, 0, black);
        {
            DWORD step;
            for (step = 0; step < 16; step++) {
                shifted(step);
            }
        }
        release(opaque);
        release(faint);
        release(params);
    }
    release(typeface);
    release(red);
    release(black);
    release(writer);
    release(target);
    target_end("d2doutline");
    ExitProcess(42);
}
