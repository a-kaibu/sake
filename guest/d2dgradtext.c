/*
 * Direct2D の線形グラデーションのブラシで DrawGlyphRun がウィンドウの描画先に描く画素と、同じブラシの塗りの画素。
 *
 * MS Gothic の 2 字を、埋め込みのビットマップのある大きさ (13) と無い大きさ (23) で、ClearType と灰色の滑らかさで描く。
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

static void draw(float em, float x, float y, void *brush) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = 2;
    run.indices = glyphs;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(x), bits(y), (DWORD)&run, (DWORD)brush, 0);
    show("drawn", end(target));
}

static void *made_linear(const float *from_to, const float stops[][5], DWORD count) {
    void *collection = NULL, *brush = NULL;
    line("stops", SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops, count, 0, 0, (DWORD)&collection));
    line("linear", SLOT(CALL4, target, TARGET_CREATE_LINEAR_GRADIENT_BRUSH)(target, (DWORD)from_to, 0, (DWORD)collection, (DWORD)&brush));
    release(collection);
    return brush;
}

void entry(void) {
    static const float two[][5] = {{0.0f, 0.0f, 0.0f, 0.0f, 1.0f}, {1.0f, 0.9f, 0.3f, 0.1f, 1.0f}};
    static const float fading[][5] = {{0.0f, 0.1f, 0.6f, 0.3f, 1.0f}, {1.0f, 1.0f, 1.0f, 1.0f, 0.3f}};
    static const float places[][4] = {{1.0f, 0.0f, 23.0f, 0.0f}, {0.0f, 2.0f, 0.0f, 14.0f}, {3.5f, 1.0f, 12.0f, 9.0f}};
    DWORD i, mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dgradtext");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    load(L"MS Gothic");
    for (i = 0; i < sizeof places / sizeof places[0]; i++) {
        void *brush = made_linear(places[i], i == 1 ? fading : two, 2);
        begin(target);
        clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
        rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
        show("filled", end(target));
        for (mode = 1; mode < 3; mode++) {
            SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, mode);
            line("mode", mode);
            draw(13.0f, 1.0f, 12.0f, brush);
            draw(23.0f, 1.0f, 15.0f, brush);
            draw(23.0f, 1.3f, 15.4f, brush);
        }
        release(brush);
    }
    release(typeface);
    release(writer);
    release(target);
    target_end("d2dgradtext");
    ExitProcess(42);
}
