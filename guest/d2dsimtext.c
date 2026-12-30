/*
 * 模した太字と斜体の MS Gothic の字を Direct2D の DrawGlyphRun で描くシナリオ。
 *
 * 太さと形を指定して選んだ書体ごとに、埋め込みのビットマップのある大きさと無い大きさで、文字の滑らかさを変えた描画先の画素を書く。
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

static void load(DWORD weight, DWORD style) {
    static const DWORD text[GLYPHS] = {'A', 'a', 'g', 0x3042, 0x6f22};
    void *collection = NULL, *family = NULL, *font = NULL;
    DWORD index = 0, found = 0;
    line("collection", SLOT(CALL2, writer, 3)(writer, (DWORD)&collection, 0));
    line("find", SLOT(CALL3, collection, 5)(collection, (DWORD)L"MS Gothic", (DWORD)&index, (DWORD)&found));
    line("family", SLOT(CALL2, collection, 4)(collection, index, (DWORD)&family));
    line("font", SLOT(CALL4, family, 7)(family, weight, 5, style, (DWORD)&font));
    line("face", SLOT(CALL1, font, 13)(font, (DWORD)&typeface));
    line("simulations", SLOT(CALL0, typeface, 6)(typeface));
    line("indices", SLOT(CALL3, typeface, 11)(typeface, (DWORD)text, GLYPHS, (DWORD)glyphs));
    release(font);
    release(family);
    release(collection);
}

static void one(float em, DWORD first, float x, float y) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = 2;
    run.indices = glyphs + first;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(x), bits(y), (DWORD)&run, (DWORD)ink, 0);
    show("drawn", end(target));
}

/* 文字の滑らかさ (既定、濃淡、なし) と、ビットマップのある大きさと無い大きさ。 */
static void styled(DWORD weight, DWORD style) {
    static const float ems[] = {13.0f, 16.0f, 23.0f};
    static const DWORD modes[] = {0, 2, 3};
    DWORD i, m;
    load(weight, style);
    for (m = 0; m < sizeof modes / sizeof modes[0]; m++) {
        SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, modes[m]);
        for (i = 0; i < sizeof ems / sizeof ems[0]; i++) {
            one(ems[i], 0, 1.0f, 14.0f);
            one(ems[i], 3, 1.25f, 14.0f);
        }
    }
    SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, 0);
    release(typeface);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dsimtext");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    ink = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    styled(700, 0);
    styled(400, 2);
    styled(700, 2);
    release(ink);
    release(writer);
    release(target);
    target_end("d2dsimtext");
    ExitProcess(42);
}
