/*
 * Direct2D の SetTextRenderingParams のゲスト: 参照の数え方と、描画の設定ごとに DrawGlyphRun がウィンドウの描画先に描く画素。
 *
 * MS Gothic の 2 字を、埋め込みのビットマップのある大きさ (13) と無い大きさ (23) で、ガンマ・コントラスト・ClearType の強さ・画素の並び・方法を一つずつ変えて描く。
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
static void *red;

/* 参照の数 (AddRef した後の Release の戻り値)。 */
static void counted(const char *name, void *object) {
    if (object) {
        SLOT(CALL0, object, 1)(object);
        line(name, SLOT(CALL0, object, D3D9_RELEASE)(object));
    } else {
        line(name, 0);
    }
}

static void draw(float em, float y, void *brush) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = 2;
    run.indices = glyphs;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(1.0f), bits(y), (DWORD)&run, (DWORD)brush, 0);
    show("drawn", end(target));
}

static void *custom(float gamma) {
    void *params = NULL;
    SLOT(CALL6, writer, 12)(writer, bits(gamma), bits(0.5f), bits(1.0f), 1, 0, (DWORD)&params);
    return params;
}

static void set(void *params) {
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, (DWORD)params);
}

/* 描かずに、また描いた後で、描画先が持つ参照の数。 */
static void held(void) {
    void *first = custom(1.4f), *second = custom(2.2f);
    set(first);
    counted("held.set", first);
    set(first);
    counted("held.again", first);
    set(second);
    counted("held.replaced", first);
    counted("held.new", second);
    set(0);
    counted("held.cleared", second);
    set(first);
    begin(target);
    line("held.empty", end(target));
    counted("held.begun", first);
    set(0);
    counted("held.begun.cleared", first);
    set(first);
    draw(23.0f, 15.0f, black);
    counted("held.drawn", first);
    set(second);
    counted("held.drawn.replaced", first);
    draw(23.0f, 15.0f, black);
    counted("held.redrawn", first);
    counted("held.redrawn.new", second);
    set(0);
    counted("held.end", second);
    release(first);
    release(second);
}

typedef struct {
    float gamma;
    float contrast;
    float level;
    DWORD geometry;
    DWORD mode;
} Setting;

static void one(const Setting *s) {
    void *params = NULL, *got = NULL;
    line("create", SLOT(CALL6, writer, 12)(writer, bits(s->gamma), bits(s->contrast), bits(s->level), s->geometry, s->mode, (DWORD)&params));
    if (!params) {
        return;
    }
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, (DWORD)params);
    counted("set", params);
    SLOT(CALL1, target, TARGET_GET_TEXT_RENDERING_PARAMS)(target, (DWORD)&got);
    line("same", got == params);
    counted("get", params);
    release(got);
    draw(13.0f, 12.0f, black);
    draw(23.0f, 15.0f, black);
    draw(23.0f, 15.0f, red);
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, 0);
    counted("unset", params);
    release(params);
}

void entry(void) {
    static const Setting settings[] = {
        {1.8f, 0.5f, 1.0f, 1, 0},
        {1.0f, 0.5f, 1.0f, 1, 0},
        {1.4f, 0.5f, 1.0f, 1, 0},
        {2.2f, 0.5f, 1.0f, 1, 0},
        {1.8f, 0.0f, 1.0f, 1, 0},
        {1.8f, 1.0f, 1.0f, 1, 0},
        {1.8f, 0.5f, 0.0f, 1, 0},
        {1.8f, 0.5f, 0.5f, 1, 0},
        {1.8f, 0.5f, 1.0f, 0, 0},
        {1.8f, 0.5f, 1.0f, 2, 0},
        {1.8f, 0.5f, 1.0f, 1, 1},
        {1.8f, 0.5f, 1.0f, 1, 2},
        {1.8f, 0.5f, 1.0f, 1, 3},
        {1.8f, 0.5f, 1.0f, 1, 4},
        {1.8f, 0.5f, 1.0f, 1, 5},
        {1.8f, 0.5f, 1.0f, 1, 6},
    };
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dparams");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    red = solid(target, 0.8f, 0.2f, 0.1f, 1.0f);
    load(L"MS Gothic");
    held();
    for (i = 0; i < sizeof settings / sizeof settings[0]; i++) {
        one(&settings[i]);
    }
    release(typeface);
    release(black);
    release(red);
    release(writer);
    release(target);
    target_end("d2dparams");
    ExitProcess(42);
}
