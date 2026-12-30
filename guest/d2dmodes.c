/*
 * 装置の文脈の混ぜ方 (SetPrimitiveBlend) と長さの単位 (SetUnitMode) を変えて描くシナリオ。
 *
 * 混ぜ方ごと、単位ごとに、長方形・楕円・線・ビットマップ・切り抜き・字の並びを描いて、描画先の画素を書く。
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

static const Iid context_iid = {0xe8f7fe7a, 0x191c, 0x466d, {0xad, 0x95, 0x97, 0x56, 0x78, 0xbd, 0xa9, 0x98}};
static void *context;
static void *black, *tint;
static void *image;

/* 一つの形を描く。 */
static void shape(DWORD kind) {
    static const float place[4] = {1.5f, 2.25f, 14.0f, 11.5f};
    static const float oval[4] = {9.0f, 8.0f, 7.5f, 5.0f};
    static const float ends[4] = {2.0f, 13.5f, 20.0f, 3.0f};
    static const float inside[4] = {2.5f, 3.0f, 9.0f, 9.5f};
    Run run = {0};
    switch (kind) {
    case 0:
        SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)tint);
        break;
    case 1:
        SLOT(CALL2, target, TARGET_FILL_ELLIPSE)(target, (DWORD)oval, (DWORD)tint);
        break;
    case 2:
        SLOT(CALL7, target, TARGET_DRAW_LINE)(target, bits(ends[0]), bits(ends[1]), bits(ends[2]), bits(ends[3]), (DWORD)tint, bits(1.5f), 0);
        break;
    case 3:
        draw_bitmap(target, image, place, 0.8f, LINEAR, NULL);
        break;
    case 4:
        clip(inside[0], inside[1], inside[2], inside[3], PER_PRIMITIVE);
        SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)place, (DWORD)tint);
        unclip();
        break;
    default:
        run.face = typeface;
        run.em = bits(13.0f);
        run.count = 2;
        run.indices = glyphs;
        SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(2.0f), bits(12.0f), (DWORD)&run, (DWORD)tint, 0);
        break;
    }
}

static void scene(const char *name, DWORD kind) {
    start();
    shape(kind);
    show(name, end(target));
}

/* `kinds` の形 (ビットは形の番号) を縁をぼかして描き、長方形と楕円を縁をぼかさずに描く。 */
static void shapes(DWORD kinds) {
    DWORD i;
    for (i = 0; i < 6; i++) {
        if (kinds & (1u << i)) {
            scene("antialiased", i);
        }
    }
    smoothing(ALIASED);
    scene("aliased", 0);
    scene("aliased", 1);
    smoothing(PER_PRIMITIVE);
}

static void blends(void) {
    /* COPY は縁をぼかさない形、MIN は加えて長方形と切り抜き、ADD と MAX はビットマップの他の全て。 */
    static const DWORD modes[] = {1, 2, 3, 4, 0};
    static const DWORD kinds[] = {0x00, 0x11, 0x37, 0x37, 0x3f};
    DWORD i;
    for (i = 0; i < sizeof modes / sizeof modes[0]; i++) {
        SLOT(CALL1, context, CONTEXT_SET_PRIMITIVE_BLEND)(context, modes[i]);
        line("blend", SLOT(CALL0, context, CONTEXT_GET_PRIMITIVE_BLEND)(context));
        shapes(kinds[i]);
    }
}

static void units(void) {
    static const DWORD modes[] = {1, 2, 0};
    DWORD i;
    SLOT(CALL2, target, TARGET_SET_DPI)(target, bits(144.0f), bits(144.0f));
    for (i = 0; i < sizeof modes / sizeof modes[0]; i++) {
        SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, modes[i]);
        line("unit", SLOT(CALL0, context, CONTEXT_GET_UNIT_MODE)(context));
        shapes(0x3f);
    }
    SLOT(CALL2, target, TARGET_SET_DPI)(target, 0, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dmodes");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    load(L"MS Gothic");
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    tint = solid(target, 0.9f, 0.3f, 0.1f, 0.4f);
    image = bitmap_from(4, 4, picture, 87, 1, 96.0f);
    line("context", SLOT(CALL2, target, 0)(target, (DWORD)&context_iid, (DWORD)&context));
    blends();
    units();
    release(context);
    release(image);
    release(tint);
    release(black);
    release(typeface);
    release(writer);
    release(target);
    target_end("d2dmodes");
    ExitProcess(42);
}
