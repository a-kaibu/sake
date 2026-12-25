/*
 * Direct2D の DrawGlyphRun がウィンドウの描画先に描く画素と、同じ字の DirectWrite の濃さの表の縦断シナリオ。
 *
 * 24 x 16 画素のウィンドウの描画先へ、文字の滑らかさ・測り方・色ごとに MS Gothic と Segoe UI の字を描き、EndDraw の後の画素を書く。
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

/* 字の濃さの表 (IDWriteGlyphRunAnalysis) を、行ごとに 16 進で書く。 */
static void texture(const char *name, DWORD glyph, float em, DWORD rendering, DWORD measuring, float x) {
    static const char digits[] = "0123456789ABCDEF";
    static unsigned char pixels[32 * 32 * 3];
    static char row[32 * 6 + 8];
    Run run = {0};
    void *analysis = NULL;
    int box[4] = {0, 0, 0, 0};
    DWORD type = rendering == 1 ? 0 : 1, each = type == 0 ? 1 : 3, hr;
    int width, height, i, j;
    run.face = typeface;
    run.em = bits(em);
    run.count = 1;
    run.indices = &glyphs[glyph];
    hr = SLOT(CALL8, writer, 23)(writer, (DWORD)&run, bits(1.0f), 0, rendering, measuring, bits(x), bits(0.0f), (DWORD)&analysis);
    line(name, hr);
    if (hr != 0) {
        return;
    }
    line("bounds", SLOT(CALL2, analysis, 3)(analysis, type, (DWORD)box));
    width = box[2] - box[0];
    height = box[3] - box[1];
    line("left", (DWORD)box[0]);
    line("top", (DWORD)box[1]);
    line("width", (DWORD)width);
    line("height", (DWORD)height);
    if (width > 0 && height > 0 && width <= 32 && height <= 32) {
        line("texture", SLOT(CALL4, analysis, 4)(analysis, type, (DWORD)box, (DWORD)pixels, width * height * each));
        for (j = 0; j < height; j++) {
            char *out = row;
            for (i = 0; i < width * (int)each; i++) {
                unsigned char v = pixels[j * width * each + i];
                if (i % each == 0) {
                    *out++ = ' ';
                }
                *out++ = digits[v >> 4];
                *out++ = digits[v & 15];
            }
            *out = 0;
            put(row);
            put("\r\n");
        }
    }
    release(analysis);
}

static void draw(const char *name, DWORD smooth, DWORD measuring, float em, float x, float y, void *brush, float back) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = 2;
    run.indices = glyphs;
    SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, smooth);
    begin(target);
    clear(target, back, back, back, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(x), bits(y), (DWORD)&run, (DWORD)brush, measuring);
    show(name, end(target));
}

void entry(void) {
    static const char *const names[] = {"default", "cleartype", "grayscale", "aliased"};
    void *black, *white, *tint;
    DWORD smooth, measuring, glyph, rendering, family;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dtext");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    white = solid(target, 1.0f, 1.0f, 1.0f, 1.0f);
    tint = solid(target, 0.9f, 0.3f, 0.1f, 0.4f);
    for (family = 0; family < 2; family++) {
    load(family == 0 ? L"MS Gothic" : L"Segoe UI");
    for (smooth = 0; smooth < 4; smooth++) {
        for (measuring = 0; measuring < 2; measuring++) {
            line("measuring", measuring);
            draw(names[smooth], smooth, measuring, 13.0f, 2.0f, 12.0f, black, 1.0f);
            draw(names[smooth], smooth, measuring, 13.0f, 2.0f, 12.0f, white, 0.0f);
            draw(names[smooth], smooth, measuring, 13.0f, 2.3f, 12.4f, black, 1.0f);
            draw(names[smooth], smooth, measuring, 13.0f, 2.0f, 12.0f, tint, 0.5f);
        }
    }
    for (glyph = 0; glyph < 2; glyph++) {
        for (rendering = 1; rendering <= 5; rendering++) {
            line("rendering", rendering);
            texture("texture", glyph, 13.0f, rendering, rendering == 2 ? 1 : (rendering == 3 ? 2 : 0), 0.0f);
            texture("texture.shifted", glyph, 13.0f, rendering, rendering == 2 ? 1 : (rendering == 3 ? 2 : 0), 0.3f);
        }
    }
    release(typeface);
    }
    release(black);
    release(white);
    release(tint);
    release(writer);
    release(target);
    target_end("d2dtext");
    ExitProcess(42);
}
