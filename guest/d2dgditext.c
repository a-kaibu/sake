/*
 * Direct2D の GDI の測り方 (classic と natural) で字を描くゲスト。
 *
 * MS Gothic と MS PGothic の字を、送り幅を渡す場合と渡さない場合の DrawGlyphRun と DrawText で、大きさと測り方ごとに描き、
 * EndDraw の後の画素を書く。比べるために測り方 0 (natural) も描く。
 */
#include "d2dpaint.h"

typedef struct {
    DWORD a;
    unsigned short b;
    unsigned short c;
    unsigned char d[8];
} Iid;

IMPORT DWORD WINAPI DWriteCreateFactory(DWORD type, const Iid *iid, void **factory);

typedef DWORD(WINAPI *Call2)(void *, DWORD);
typedef DWORD(WINAPI *Call4)(void *, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call5)(void *, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call6)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call7)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
typedef DWORD(WINAPI *Call8)(void *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);
#define AT(object, index, type) ((type)(*(void ***)(object))[index])

#define CREATE_TEXT_FORMAT 15
#define CREATE_TEXT_LAYOUT 18
#define SET_TEXT_ALIGNMENT 3
#define SET_PARAGRAPH_ALIGNMENT 4
#define SET_WORD_WRAPPING 5
#define SET_UNDERLINE 36
#define SET_STRIKETHROUGH 37
#define OPTIONS_NONE 0u
#define OPTIONS_CLIP 2u

static const Iid IID_DWRITE_FACTORY = {0xb859ee5a, 0xd838, 0x4b5b, {0xa2, 0xe8, 0x1a, 0xdc, 0x7d, 0x93, 0xdb, 0x48}};

static void *writer;
static void *black;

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

#define CLASSIC 1u
#define NATURAL_GDI 2u

static void *typeface;
static unsigned short glyphs[2];

static void load(const unsigned short *family_name, DWORD first, DWORD second) {
    DWORD text[2];
    void *collection = NULL, *family = NULL, *font = NULL;
    DWORD index = 0, found = 0;
    text[0] = first;
    text[1] = second;
    line("collection", SLOT(CALL2, writer, 3)(writer, (DWORD)&collection, 0));
    line("find", SLOT(CALL3, collection, 5)(collection, (DWORD)family_name, (DWORD)&index, (DWORD)&found));
    line("family", SLOT(CALL2, collection, 4)(collection, index, (DWORD)&family));
    line("font", SLOT(CALL2, family, 5)(family, 0, (DWORD)&font));
    line("face", SLOT(CALL1, font, 13)(font, (DWORD)&typeface));
    line("indices", SLOT(CALL3, typeface, 11)(typeface, (DWORD)text, 2, (DWORD)glyphs));
    release(font);
    release(family);
    release(collection);
}

static void glyph_run(const char *name, float em, float x, const float *advances, DWORD measuring) {
    Run run = {0};
    run.face = typeface;
    run.em = bits(em);
    run.count = 2;
    run.indices = glyphs;
    run.advances = advances;
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    SLOT(CALL5, target, TARGET_DRAW_GLYPH_RUN)(target, bits(x), bits(13.0f), (DWORD)&run, (DWORD)black, measuring);
    show(name, end(target));
}

static void runs(void) {
    static const float ems[] = {9.0f, 11.0f, 12.0f, 13.0f, 14.0f, 15.0f, 17.0f, 13.4f, 12.5f, 23.0f};
    static const float spaced[][2] = {{5.25f, 6.0f}, {5.5f, 6.0f}, {6.6f, 6.0f}};
    DWORD i, measuring;
    for (i = 0; i < sizeof ems / sizeof ems[0]; i++) {
        for (measuring = 0; measuring <= NATURAL_GDI; measuring++) {
            glyph_run("run", ems[i], 1.0f, NULL, measuring);
        }
    }
    for (measuring = CLASSIC; measuring <= NATURAL_GDI; measuring++) {
        glyph_run("run.fraction", 13.0f, 1.4f, NULL, measuring);
        for (i = 0; i < sizeof spaced / sizeof spaced[0]; i++) {
            glyph_run("run.advances", 13.0f, 2.3f, spaced[i], measuring);
        }
        transform(target, 1.5f, 0.0f, 0.0f, 1.5f, 0.0f, -5.0f);
        glyph_run("run.scaled", 9.0f, 1.0f, NULL, measuring);
        transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
        SLOT(CALL2, target, TARGET_SET_DPI)(target, bits(144.0f), bits(144.0f));
        glyph_run("run.dots", 9.0f, 1.0f, NULL, measuring);
        SLOT(CALL2, target, TARGET_SET_DPI)(target, 0, 0);
    }
}

static void format_text(const char *name, const unsigned short *family_name, float em, DWORD measuring) {
    float place[4] = {1.0f, 0.0f, 40.0f, 16.0f};
    void *made = NULL;
    line("format", AT(writer, CREATE_TEXT_FORMAT, Call8)(writer, (DWORD)family_name, 0, 400, 0, 5, bits(em), (DWORD)L"ja-jp", (DWORD)&made));
    begin(target);
    clear(target, 1.0f, 1.0f, 1.0f, 1.0f);
    AT(target, TARGET_DRAW_TEXT, Call7)(target, (DWORD)L"Wa", 2, (DWORD)made, (DWORD)place, (DWORD)black, OPTIONS_NONE, measuring);
    show(name, end(target));
    release(made);
}

static void texts(void) {
    static const float ems[] = {11.0f, 13.0f, 15.0f, 13.4f};
    DWORD i, measuring;
    for (i = 0; i < sizeof ems / sizeof ems[0]; i++) {
        for (measuring = CLASSIC; measuring <= NATURAL_GDI; measuring++) {
            format_text("text.gothic", L"MS Gothic", ems[i], measuring);
            format_text("text.pgothic", L"MS PGothic", ems[i], measuring);
        }
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dgditext");
    line("dwrite", DWriteCreateFactory(0, &IID_DWRITE_FACTORY, &writer));
    black = solid(target, 0.0f, 0.0f, 0.0f, 1.0f);
    load(L"MS Gothic", 'W', 'a');
    runs();
    release(typeface);
    load(L"MS PGothic", 'W', 'a');
    runs();
    release(typeface);
    load(L"MS PGothic", 'i', 'l');
    runs();
    release(typeface);
    texts();
    release(black);
    release(writer);
    release(target);
    target_end("d2dgditext");
    ExitProcess(42);
}
