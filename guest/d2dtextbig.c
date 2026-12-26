/*
 * 埋め込みのビットマップが無い大きさの MS Gothic の字を、DirectWrite の濃さの表と Direct2D の DrawGlyphRun で描くシナリオ。
 *
 * 大きさごとに 勧められる描き方、描き方 3〜5 の濃さの表 (原点をずらしたものも)、描画先の画素 (ClearType と濃淡) を書く。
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
static void *black;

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

static void texture(const Run *run, DWORD mode, float x, float y) {
    static const char digits[] = "0123456789ABCDEF";
    static unsigned char pixels[65536];
    static char text[512];
    void *analysis = NULL;
    int bounds[4] = {0};
    DWORD hr = SLOT(CALL8, writer, 23)(writer, (DWORD)run, bits(1.0f), 0, mode, 0, bits(x), bits(y), (DWORD)&analysis);
    int wide, tall, row, column;
    line("analysis", hr);
    if (hr) {
        return;
    }
    line("bounds", SLOT(CALL2, analysis, 3)(analysis, 1, (DWORD)bounds));
    line("left", (DWORD)bounds[0]);
    line("top", (DWORD)bounds[1]);
    wide = (bounds[2] - bounds[0]) * 3;
    tall = bounds[3] - bounds[1];
    line("width", (DWORD)(bounds[2] - bounds[0]));
    line("height", (DWORD)tall);
    if (wide > 0 && wide < 250 && tall > 0 && (DWORD)(wide * tall) <= sizeof pixels) {
        line("alpha", SLOT(CALL4, analysis, 4)(analysis, 1, (DWORD)bounds, (DWORD)pixels, (DWORD)(wide * tall)));
        for (row = 0; row < tall; row++) {
            for (column = 0; column < wide; column++) {
                unsigned char value = pixels[row * wide + column];
                text[column * 2] = digits[value >> 4];
                text[column * 2 + 1] = digits[value & 15];
            }
            text[wide * 2] = 0;
            put(" ");
            put(text);
            put("\r\n");
        }
    }
    release(analysis);
}

static void one(const Run *run, float x, float y) {
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(x), bits(y), (DWORD)run, (DWORD)black, 0);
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

/* 原点の小数と、大きさの小数が塗りに与える影響。 */
static void placed(void) {
    static const float across[] = {0.04f, 0.09f, 0.13f, 0.18f, 0.26f, 0.45f, 0.5f, 0.55f, 0.74f, 0.93f};
    static const float ems[] = {24.25f, 24.5f, 24.75f, 25.5f, 26.4999f, 26.5f};
    DWORD i;
    Run run = single(23.0f, glyphs, 1);
    for (i = 0; i < sizeof across / sizeof across[0]; i++) {
        line("x", bits(across[i]));
        texture(&run, 5, across[i], 0.0f);
        line("y", bits(across[i]));
        texture(&run, 5, 0.0f, across[i]);
    }
    for (i = 0; i < sizeof ems / sizeof ems[0]; i++) {
        Run sized = single(ems[i], glyphs, 1);
        line("em", bits(ems[i]));
        texture(&sized, 5, 0.0f, 0.0f);
    }
}

/* Direct2D が渡す位置: 基線の小数、小数の送り幅、平行移動。 */
static void drawn(void) {
    static const float places[][2] = {{1.0f, 14.0f}, {1.09f, 14.0f}, {1.3f, 14.0f}, {1.5f, 14.0f}, {1.93f, 14.0f}, {1.0f, 14.3f}, {1.0f, 14.5f}, {1.0f, 13.7f}};
    static const float advances[2] = {11.5f, 11.5f};
    DWORD i;
    Run run = single(23.0f, glyphs, 2);
    Run half = single(24.5f, glyphs, 1);
    for (i = 0; i < sizeof places / sizeof places[0]; i++) {
        one(&run, places[i][0], places[i][1]);
    }
    run.advances = advances;
    one(&run, 1.0f, 14.0f);
    one(&run, 1.25f, 14.0f);
    one(&half, 1.0f, 14.0f);
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.4f, 0.6f);
    one(&run, 1.0f, 14.0f);
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
}

/* 多くの字で、走査変換の違いを探す。 */
static void many(void) {
    static const DWORD text[] = {'B', 'G', 'Q', 'S', '&', '@', 'e', 's', '8', '0', 0x3044, 0x3046, 0x3048, 0x304a, 0x306e, 0x307e, 0x3081, 0x3089, 0x308b, 0x30d0, 0x6c38, 0x8a9e, 0x65e5, 0x672c, 0x9b31};
    static unsigned short indices[sizeof text / sizeof text[0]];
    DWORD i;
    line("indices", SLOT(CALL3, typeface, 11)(typeface, (DWORD)text, sizeof text / sizeof text[0], (DWORD)indices));
    for (i = 0; i < sizeof text / sizeof text[0]; i++) {
        Run run = single(i < 20 ? 23.0f : 32.0f, indices + i, 1);
        line("glyph", text[i]);
        texture(&run, 5, 0.0f, 0.0f);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dtextbig");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    load(L"MS Gothic");
    placed();
    drawn();
    many();
    release(typeface);
    release(black);
    release(writer);
    release(target);
    target_end("d2dtextbig");
    ExitProcess(42);
}
