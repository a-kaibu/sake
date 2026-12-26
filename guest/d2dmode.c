/*
 * Direct2D の字の描き方 (DWRITE_RENDERING_MODE の 1 から 5) ごとに、DrawGlyphRun がウィンドウの描画先に描く画素のゲスト。
 *
 * MS Gothic の字を、埋め込みのビットマップのある大きさ (13) と輪郭で描く大きさ (23) で描く。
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


static void draw(float em, DWORD first) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = 2;
    run.indices = glyphs + first;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(1.0f), bits(15.0f), (DWORD)&run, (DWORD)black, 0);
    show("drawn", end(target));
}

static void one(DWORD mode, DWORD bitmap, DWORD outline) {
    void *params = NULL;
    line("create", SLOT(CALL6, writer, 12)(writer, bits(1.8f), bits(0.5f), bits(1.0f), 1, mode, (DWORD)&params));
    if (!params) {
        return;
    }
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, (DWORD)params);
    if (bitmap) {
        draw(13.0f, 0);
    }
    if (outline) {
        draw(23.0f, 0);
    }
    SLOT(CALL1, target, TARGET_SET_TEXT_RENDERING_PARAMS)(target, 0);
    release(params);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dmode");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    load(L"MS Gothic");
    /* 命令で整える四つはビットマップの大きさ、NATURAL_SYMMETRIC は輪郭の大きさで描く。 */
    one(1, 1, 0);
    one(2, 1, 0);
    one(3, 1, 0);
    one(4, 1, 0);
    one(5, 0, 1);
    release(typeface);
    release(black);
    release(writer);
    release(target);
    target_end("d2dmode");
    ExitProcess(42);
}
