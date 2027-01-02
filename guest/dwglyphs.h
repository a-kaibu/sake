/* GetGlyphs と GetGlyphPlacements を呼んで、並びを書く。 */
typedef unsigned short WORD;

typedef HRESULT(WINAPI *ANALYZERFN)(void *self, void **got);
typedef struct {
    WORD script;
    DWORD shapes;
} ANALYSIS;
typedef HRESULT(WINAPI *GLYPHSFN)(void *self, const WCHAR *text, DWORD length, void *face, BOOL sideways, BOOL rtl, const ANALYSIS *script, const WCHAR *locale, void *numbers, const void **features, const DWORD *feature_lengths, DWORD ranges, DWORD max, WORD *clusters, WORD *text_props, WORD *glyphs, WORD *glyph_props, DWORD *count);
typedef HRESULT(WINAPI *PLACEFN)(void *self, const WCHAR *text, const WORD *clusters, WORD *text_props, DWORD length, const WORD *glyphs, const WORD *glyph_props, DWORD count, void *face, float size, BOOL sideways, BOOL rtl, const ANALYSIS *script, const WCHAR *locale, const void **features, const DWORD *feature_lengths, DWORD ranges, float *advances, float *offsets);
typedef HRESULT(WINAPI *SIMULATEFN)(void *self, void **got);

static void *analyzer;
static WORD clusters[64], text_props[64], glyphs[64], glyph_props[64];
static float advances[64], offsets[128];

static void add_words(const char *name, const WORD *words, DWORD count) {
    DWORD i;
    add(name);
    for (i = 0; i < count; i++) {
        add(" ");
        add_hex(words[i], 4);
    }
    flush();
}
static void add_floats(const char *name, const float *values, DWORD count) {
    DWORD i;
    add(name);
    for (i = 0; i < count; i++) {
        add(" ");
        add_hex(*(const DWORD *)(const void *)&values[i], 8);
    }
    flush();
}

static DWORD get(void *face, const WCHAR *text, DWORD length, BOOL rtl, const ANALYSIS *analysis, const WCHAR *locale, DWORD max, DWORD *count) {
    return (DWORD)SLOT(analyzer, 7, GLYPHSFN)(analyzer, text, length, face, FALSE, rtl, analysis, locale, NULL, NULL, NULL, 0, max, clusters, text_props, glyphs, glyph_props, count);
}

/* `text` を組んで並びを書き、送り幅を求めて直った単位の性質も書く。 */
static void shape(void *face, const WCHAR *text, WORD script, BOOL rtl, float size, DWORD max, const WCHAR *locale) {
    ANALYSIS analysis;
    DWORD length = 0, count = 0xdeadbeef, i, hr;
    analysis.script = script;
    analysis.shapes = script == 1;
    while (text[length] != 0) {
        length++;
    }
    for (i = 0; i < 64; i++) {
        clusters[i] = text_props[i] = glyphs[i] = glyph_props[i] = 0xeeee;
    }
    add("text \"");
    add_wide(text);
    add_field("\" script ", script);
    add_field(" rtl ", (DWORD)rtl);
    add_field(" max ", max);
    hr = get(face, text, length, rtl, &analysis, locale, max, &count);
    add(" hr ");
    add_hex(hr, 8);
    add_field(" count ", count);
    flush();
    if (hr != 0) {
        add_words(" glyphs", glyphs, 2);
        return;
    }
    add_words(" clusters", clusters, length);
    add_words(" text", text_props, length);
    add_words(" glyphs", glyphs, count);
    add_words(" props", glyph_props, count);
    for (i = 0; i < 64; i++) {
        advances[i] = -1.0f;
    }
    for (i = 0; i < 128; i++) {
        offsets[i] = -1.0f;
    }
    hr = (DWORD)SLOT(analyzer, 8, PLACEFN)(analyzer, text, clusters, text_props, length, glyphs, glyph_props, count, face, size, FALSE, rtl, &analysis, locale, NULL, NULL, 0, advances, offsets);
    line(" place", hr);
    if (hr != 0) {
        return;
    }
    add_floats(" advances", advances, count);
    add_floats(" offsets", offsets, count * 2);
    add_words(" after", text_props, length);
}
