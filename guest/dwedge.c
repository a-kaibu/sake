/*
 * 書体の実体と文字列の、端の値の答え。MS Gothic の普通の書体で確かめる。
 *
 * - gdi: 画素にした大きさが 0 に近いか、とても大きいときの GetGdiCompatibleMetrics。
 * - edge: 寸法が設計のままになる、最も大きい小さな大きさ (二分して探す)。
 * - turned: 変換の行列を渡した GetGdiCompatibleMetrics。
 * - mode: 画素にした大きさが 1 に満たないときの GetRecommendedRenderingMode。
 * - text: 0x7FFFFFFF を超える入れ物の大きさの GetString と GetLocaleName。
 * - empty outline: 字の無い並びの、誤った大きさと NULL の受け手の GetGlyphRunOutline。
 * - table: 二度取った表が同じポインタか、放した後と、実体を放した後。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *GDIFN)(void *self, DWORD em, DWORD ppd, const void *transform, unsigned short *metrics);
typedef HRESULT(WINAPI *MODEFN)(void *self, DWORD em, DWORD ppd, DWORD measuring, void *params, DWORD *mode);
typedef HRESULT(WINAPI *TABLEFN)(void *self, DWORD tag, const void **data, DWORD *size, void **context, BOOL *exists);
typedef void(WINAPI *RELEASETABLEFN)(void *self, void *context);
typedef HRESULT(WINAPI *OUTLINEFN)(void *self, DWORD em, const unsigned short *glyphs, const DWORD *advances, const void *offsets, DWORD count, BOOL sideways, BOOL right_to_left, void *sink);
typedef HRESULT(WINAPI *DESIGNFN)(void *self, const unsigned short *glyphs, DWORD count, int *metrics, BOOL sideways);

static const WCHAR GOTHIC[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR ARIAL[] = {'A', 'r', 'i', 'a', 'l', 0};
static const WCHAR WINGDINGS[] = {'W', 'i', 'n', 'g', 'd', 'i', 'n', 'g', 's', 0};
static const WCHAR CONSOLE[] = {'C', 'a', 's', 'c', 'a', 'd', 'i', 'a', ' ', 'C', 'o', 'd', 'e', 0};
static void *family;
static void *font;
static void *face;
static void *params;
static void *strings;
static unsigned short words[10];

/* 変換の行列。NULL なら渡さない。 */
static const DWORD *matrix;

static void gdi(DWORD em, DWORD ppd) {
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 10; i++) {
        words[i] = 0x7777;
    }
    hr = SLOT(face, 16, GDIFN)(face, em, ppd, matrix, words);
    add("gdi ");
    add_hex(em, 8);
    add(" ");
    add_hex(ppd, 8);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    for (i = 0; i < 10; i++) {
        add(i == 0 ? " " : ",");
        add_hex(words[i], 4);
    }
    flush();
}
/* 大きさ em・比 ppd の寸法が、大きさ 0 に近いときの (設計のままの) 寸法と同じか。 */
static BOOL raw(void *of, DWORD em, DWORD ppd) {
    unsigned short design[10], got[10];
    DWORD i;
    SLOT(of, 8, METRICSFN)(of, design);
    SLOT(of, 16, GDIFN)(of, em, ppd, NULL, got);
    for (i = 0; i < 10; i++) {
        if (got[i] != design[i]) {
            return FALSE;
        }
    }
    return TRUE;
}
static void edge(const WCHAR *name) {
    static const DWORD RATIOS[] = {F_ONE, 0x3fa00000u, 0x40400000u, 0x3e99999au, 0x42c80000u};
    void *home = NULL, *of = NULL, *body = NULL;
    DWORD index = 0, i;
    BOOL exists = 0;
    SLOT(collection, 5, FINDFN)(collection, name, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &home);
    SLOT(home, 5, ATFN)(home, 0, &of);
    SLOT(of, 13, OUTFN)(of, &body);
    for (i = 0; i < COUNT(RATIOS); i++) {
        DWORD low = 0x20000000u, high = 0x3f000000u;
        while (high - low > 1) {
            DWORD middle = low + (high - low) / 2;
            if (raw(body, middle, RATIOS[i])) {
                low = middle;
            } else {
                high = middle;
            }
        }
        add("edge \"");
        add_wide(name);
        add("\" ");
        add_hex(RATIOS[i], 8);
        add(" raw=");
        add_hex(low, 8);
        flush();
    }
    release(body);
    release(of);
    release(home);
}
static void turned(void) {
    /* 恒等、2 倍、横だけ 2 倍、縦だけ 2 倍、90 度の回転、縦の反転、ずらし、0、NaN、斜め、3/4 倍、一つだけ NaN か無限大、
     * 二乗があふれるか 0 になる値、比の整数でない行。 */
    static const DWORD MATRICES[][6] = {
        {F_ONE, 0, 0, F_ONE, 0, 0},
        {0x40000000u, 0, 0, 0x40000000u, 0, 0},
        {0x40000000u, 0, 0, F_ONE, 0, 0},
        {F_ONE, 0, 0, 0x40000000u, 0, 0},
        {0, F_ONE, 0xbf800000u, 0, 0, 0},
        {F_ONE, 0, 0, 0xbf800000u, 0, 0},
        {F_ONE, 0, 0, F_ONE, 0x40400000u, 0x40a00000u},
        {0, 0, 0, 0, 0, 0},
        {0x7fc00000u, 0, 0, 0x7fc00000u, 0, 0},
        {F_ONE, 0, F_ONE, F_ONE, 0, 0},
        {0x3f400000u, 0, 0, 0x3f400000u, 0, 0},
        {0x7fc00000u, 0, 0, F_ONE, 0, 0},
        {F_ONE, 0x7fc00000u, 0, F_ONE, 0, 0},
        {F_ONE, 0, 0x7fc00000u, F_ONE, 0, 0},
        {F_ONE, 0, 0, F_ONE, 0x7fc00000u, 0},
        {F_ONE, 0, 0, F_ONE, 0, 0x7fc00000u},
        {F_ONE, 0, 0, 0x7f800000u, 0, 0},
        {0x7f800000u, 0, 0, F_ONE, 0, 0},
        {F_ONE, 0x7f800000u, 0, F_ONE, 0, 0},
        {F_ONE, 0, 0x7f800000u, F_ONE, 0, 0},
        {F_ONE, 0, 0, F_ONE, 0x7f800000u, 0},
        {F_ONE, 0, 0, F_ONE, 0, 0x7f800000u},
        {F_ONE, 0, 0x60000000u, F_ONE, 0, 0},
        {F_ONE, 0, 0x1f000000u, 0x1f000000u, 0, 0},
        {F_ONE, 0, 0x3e99999au, 0x3f666666u, 0, 0},
        {F_ONE, 0, 0x3fb33333u, 0x3f19999au, 0, 0},
    };
    DWORD i;
    for (i = 0; i < COUNT(MATRICES); i++) {
        add_field("turned ", i);
        add(" ");
        matrix = MATRICES[i];
        gdi(0x41500000u, F_ONE);
        add_field("turned ", i);
        add(" ");
        gdi(0x41900000u, 0x3fa00000u);
    }
    matrix = NULL;
}
static void mode(DWORD em) {
    DWORD got = MARK;
    HRESULT hr = SLOT(face, 15, MODEFN)(face, em, F_ONE, 0, params, &got);
    add("mode ");
    add_hex(em, 8);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" mode=", got);
    flush();
}
static void copied(DWORD slot, DWORD index, DWORD size) {
    HRESULT hr;
    text[0] = 'z';
    text[1] = 'z';
    text[2] = 0;
    hr = SLOT(strings, slot, TEXTFN)(strings, index, text, size);
    add_field("text.", slot);
    add_field(".", index);
    add(" size=");
    add_hex(size, 8);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add(" text=\"");
    add_wide(text);
    add("\"");
    flush();
}
static void bad_index(void) { copied(8, 9, 0x80000000u); }
static void null_text(void) { result("null text", SLOT(strings, 8, TEXTFN)(strings, 0, NULL, 10)); }
static void null_text_none(void) { result("null text none", SLOT(strings, 8, TEXTFN)(strings, 0, NULL, 0)); }
static void null_text_bad(void) { result("null text bad", SLOT(strings, 8, TEXTFN)(strings, 9, NULL, 10)); }
static void null_design(void) {
    int metrics[7] = {1, 1, 1, 1, 1, 1, 1};
    result("null design", SLOT(face, 10, DESIGNFN)(face, NULL, 1, metrics, 0));
    line(" first", (DWORD)metrics[0]);
}
static void null_design_out(void) {
    unsigned short glyph = 1;
    result("null design out", SLOT(face, 10, DESIGNFN)(face, &glyph, 1, NULL, 0));
}
static void none_design(void) {
    unsigned short glyph = 1;
    int metrics[7];
    result("none design", SLOT(face, 10, DESIGNFN)(face, &glyph, 0, metrics, 0));
}
static void null_gdi(void) { result("null gdi", SLOT(face, 16, GDIFN)(face, F_ONE, F_ONE, NULL, NULL)); }
/* 字の無い並びは受け手を呼ばないので、受け手は書体の実体で足りる。 */
static void no_outline(const char *name, DWORD em, void *sink) {
    result(name, SLOT(face, 14, OUTLINEFN)(face, em, NULL, NULL, NULL, 0, 0, 0, sink));
}
static void empty_outline(void) {
    no_outline("empty outline", F_ONE, face);
    no_outline("empty outline wrong em", 0, face);
    no_outline("empty outline null sink", F_ONE, NULL);
}
static void tables(void) {
    const void *first = NULL, *second = NULL, *third = NULL;
    void *contexts[3] = {NULL, NULL, NULL};
    DWORD size = 0;
    BOOL exists = 0;
    TABLEFN get = SLOT(face, 12, TABLEFN);
    RELEASETABLEFN drop = SLOT(face, 13, RELEASETABLEFN);
    get(face, 0x64616568u, &first, &size, &contexts[0], &exists);
    get(face, 0x64616568u, &second, &size, &contexts[1], &exists);
    line("table same", second == first);
    line(" context", kind_of(contexts[0]));
    line(" context same", contexts[1] == contexts[0]);
    drop(face, contexts[1]);
    line(" kept", *(const DWORD *)first);
    get(face, 0x61656868u, &third, &size, &contexts[2], &exists);
    line(" other table", third == first);
    line(" other context", contexts[2] == contexts[0]);
    drop(face, contexts[2]);
    drop(face, contexts[0]);
    get(face, 0x46464323u, &third, &size, &contexts[2], &exists);
    line(" absent context", kind_of(contexts[2]));
    drop(face, NULL);
    line(" face", release(face));
}

void entry(void) {
    static const DWORD SMALL[] = {F_MIN, 0x00800000u, 0x0c800000u, 0x2f800000u, 0x3a83126fu, 0x3dcccccdu, 0x3e99999au, 0x3effffffu, 0x3f000000u, 0x3f000001u, 0x3f400000u};
    static const DWORD LARGE[] = {0x447a0000u, 0x47c35000u, 0x4b800000u, 0x4f000000u, 0x60000000u, F_MAX};
    DWORD index = 0, i;
    BOOL exists = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwedge");
    SLOT(collection, 5, FINDFN)(collection, GOTHIC, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 6, OUTFN)(family, &strings);
    SLOT(family, 5, ATFN)(family, 0, &font);
    SLOT(font, 13, OUTFN)(font, &face);
    SLOT(factory, 10, OUTFN)(factory, &params);
    for (i = 0; i < COUNT(SMALL); i++) {
        gdi(SMALL[i], F_ONE);
        mode(SMALL[i]);
    }
    gdi(F_MIN, F_MIN);
    for (i = 0; i < COUNT(LARGE); i++) {
        gdi(LARGE[i], F_ONE);
        gdi(LARGE[i], LARGE[i]);
    }
    edge(GOTHIC);
    edge(ARIAL);
    edge(WINGDINGS);
    edge(CONSOLE);
    turned();
    copied(6, 0, 0x7fffffffu);
    copied(6, 0, 0x80000000u);
    copied(8, 0, 0x7fffffffu);
    copied(8, 0, 0x80000000u);
    copied(8, 0, 0xffffffffu);
    guarded("bad index", bad_index);
    at = 0;
    guarded("null text none", null_text_none);
    guarded("null text bad", null_text_bad);
    guarded("null design", null_design);
    guarded("null design out", null_design_out);
    guarded("none design", none_design);
    guarded("null gdi", null_gdi);
    guarded("empty outline", empty_outline);
    add_ref(face);
    tables();
    guarded("null text", null_text);
    put("dwedge: done\r\n");
    ExitProcess(42);
}
