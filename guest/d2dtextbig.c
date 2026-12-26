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

static void draw(const char *name, const Run *run, DWORD antialias) {
    SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, antialias);
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(1.0f), bits(14.0f), (DWORD)run, (DWORD)black, 0);
    show(name, end(target));
    SLOT(CALL1, target, TARGET_SET_TEXT_ANTIALIAS_MODE)(target, 0);
}

static void sizes(void) {
    static const float ems[] = {23.0f, 24.0f, 27.5f, 32.0f, 48.0f};
    DWORD size, glyph;
    for (size = 0; size < sizeof ems / sizeof ems[0]; size++) {
        DWORD mode = 0xffffffffu;
        line("em", bits(ems[size]));
        line("recommended", SLOT(CALL5, typeface, 15)(typeface, bits(ems[size]), bits(1.0f), 0, 0, (DWORD)&mode));
        line("mode", mode);
        for (glyph = 0; glyph < GLYPHS; glyph++) {
            Run run = {0};
            run.face = typeface;
            run.em = bits(ems[size]);
            run.count = 1;
            run.indices = glyphs + glyph;
            line("glyph", glyph);
            texture(&run, 3, 0.0f, 0.0f);
            texture(&run, 4, 0.0f, 0.0f);
            texture(&run, 5, 0.0f, 0.0f);
            if (size < 2) {
                texture(&run, 5, 0.4f, 0.6f);
                draw("cleartype", &run, 0);
                draw("grayscale", &run, 2);
            }
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dtextbig");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    load(L"MS Gothic");
    sizes();
    release(typeface);
    release(black);
    release(writer);
    release(target);
    target_end("d2dtextbig");
    ExitProcess(42);
}
