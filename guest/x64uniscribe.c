/* x64 の Uniscribe の 22 の関数。SCRIPT_CACHE と SCRIPT_STRING_ANALYSIS の置き場と、ScriptGetProperties の表は
 * 番地の幅 (8 バイト)。番地の値は書かず、空かどうかだけを書く。 */
#include "row.h"

typedef unsigned short WORD;
typedef unsigned short WCHAR;
typedef unsigned char BYTE;
typedef void *HDC;

static const WCHAR FACE[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};

IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT void *WINAPI CreateFontW(int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline, DWORD strikeout, DWORD charset, DWORD out, DWORD clip, DWORD quality, DWORD pitch, const WCHAR *face);
IMPORT void *WINAPI SelectObject(HDC dc, void *object);

IMPORT long WINAPI ScriptApplyDigitSubstitution(const DWORD *digits, DWORD *control, WORD *state);
IMPORT long WINAPI ScriptBreak(const WCHAR *text, int count, const WORD *analysis, BYTE *attributes);
IMPORT long WINAPI ScriptCPtoX(int at, int trailing, int chars, int glyphs, const WORD *clusters, const WORD *visible, const int *steps, const WORD *analysis, int *x);
IMPORT long WINAPI ScriptXtoCP(int x, int chars, int glyphs, const WORD *clusters, const WORD *visible, const int *steps, const WORD *analysis, int *at, int *trailing);
IMPORT long WINAPI ScriptFreeCache(void **cache);
IMPORT long WINAPI ScriptGetFontProperties(HDC dc, void **cache, DWORD *properties);
IMPORT long WINAPI ScriptGetProperties(const DWORD *const **properties, int *count);
IMPORT long WINAPI ScriptItemize(const WCHAR *text, int count, int room, const DWORD *control, const WORD *state, DWORD *items, int *found);
IMPORT long WINAPI ScriptJustify(const WORD *visible, const int *steps, int count, int extra, int kashida, int *out);
IMPORT long WINAPI ScriptRecordDigitSubstitution(DWORD locale, DWORD *digits);
IMPORT long WINAPI ScriptShape(HDC dc, void **cache, const WCHAR *text, int count, int room, WORD *analysis, WORD *glyphs, WORD *clusters, WORD *visible, int *made);
IMPORT long WINAPI ScriptPlace(HDC dc, void **cache, const WORD *glyphs, int count, const WORD *visible, WORD *analysis, int *steps, int *offsets, int *abc);
IMPORT long WINAPI ScriptTextOut(HDC dc, void **cache, int x, int y, unsigned int options, const void *rect, const WORD *analysis, const WCHAR *reserved, int zero, const WORD *glyphs, int count, const int *steps, const int *justified, const void *offsets);
IMPORT long WINAPI ScriptStringAnalyse(HDC dc, const void *text, int count, int room, int charset, DWORD flags, int width, const DWORD *control, const WORD *state, const int *steps, const void *tabs, const BYTE *classes, void **out);
IMPORT long WINAPI ScriptStringCPtoX(void *string, int at, int trailing, int *x);
IMPORT long WINAPI ScriptStringXtoCP(void *string, int x, int *at, int *trailing);
IMPORT long WINAPI ScriptStringFree(void **string);
IMPORT long WINAPI ScriptStringGetLogicalWidths(void *string, int *widths);
IMPORT long WINAPI ScriptStringOut(void *string, int x, int y, unsigned int options, const void *rect, int from, int to, BOOL disabled);
IMPORT const int *WINAPI ScriptString_pSize(void *string);
IMPORT const int *WINAPI ScriptString_pcOutChars(void *string);
IMPORT const BYTE *WINAPI ScriptString_pLogAttr(void *string);

#define ROOM 16

static const WCHAR TEXT[] = {'A', 'b', ' ', '1', '2'};

static void values(const char *name, long answer, const int *at, int count) {
    int i;
    add_text(name);
    add('=');
    add_hex((DWORD)answer, 8);
    for (i = 0; i < count; i++) {
        add(' ');
        add_number((DWORD)at[i]);
    }
    finish();
}

static void shorts(const char *name, long answer, const WORD *at, int count) {
    int wide[ROOM];
    int i;
    for (i = 0; i < count; i++) {
        wide[i] = at[i];
    }
    values(name, answer, wide, count);
}

static void bytes(const char *name, long answer, const BYTE *at, int count) {
    int wide[ROOM];
    int i;
    for (i = 0; i < count; i++) {
        wide[i] = at[i];
    }
    values(name, answer, wide, count);
}

static void tables(void) {
    const DWORD *const *properties = 0;
    int count = 0;
    DWORD digits[2] = {0, 0};
    DWORD control = 0;
    WORD state = 0;
    int words[3];
    long answer = ScriptGetProperties(&properties, &count);
    words[0] = count;
    words[1] = (int)properties[0][0];
    words[2] = (int)properties[9][0];
    values("properties", answer, words, 3);
    values("properties.none", ScriptGetProperties(0, 0), words, 0);
    answer = ScriptRecordDigitSubstitution(0x409, digits);
    values("record", answer, (const int *)digits, 2);
    answer = ScriptApplyDigitSubstitution(digits, &control, &state);
    words[0] = (int)control;
    words[1] = state;
    values("apply", answer, words, 2);
}

static void analyse_runs(HDC dc) {
    DWORD items[ROOM * 2];
    int found = 0;
    BYTE attributes[ROOM];
    void *cache = 0;
    DWORD properties[4] = {16, 0, 0, 0};
    WORD glyphs[ROOM], clusters[ROOM], visible[ROOM], analysis[2];
    int made = 0, steps[ROOM], offsets[ROOM * 2], abc[3], justified[ROOM], x = 0, at = 0, trailing = 0;
    long answer = ScriptItemize(TEXT, 5, ROOM - 1, 0, 0, items, &found);
    values("itemize", answer, (const int *)items, 4);
    analysis[0] = (WORD)items[1];
    analysis[1] = (WORD)(items[1] >> 16);
    answer = ScriptBreak(TEXT, 5, analysis, attributes);
    bytes("break", answer, attributes, 5);
    answer = ScriptGetFontProperties(dc, &cache, properties);
    values("font", answer, (const int *)properties, 4);
    add_text(cache != 0 ? "cache=made" : "cache=none");
    finish();
    analysis[0] = 0;
    analysis[1] = 0;
    answer = ScriptShape(dc, &cache, TEXT, 3, ROOM, analysis, glyphs, clusters, visible, &made);
    shorts("shape.glyphs", answer, glyphs, 3);
    shorts("shape.clusters", answer, clusters, 3);
    answer = ScriptPlace(dc, &cache, glyphs, made, visible, analysis, steps, offsets, abc);
    values("place", answer, steps, 3);
    values("place.abc", answer, abc, 3);
    answer = ScriptJustify(visible, steps, made, 10, 1, justified);
    values("justify", answer, justified, 3);
    answer = ScriptCPtoX(2, 0, 3, made, clusters, visible, steps, analysis, &x);
    values("cptox", answer, &x, 1);
    answer = ScriptXtoCP(x + 1, 3, made, clusters, visible, steps, analysis, &at, &trailing);
    values("xtocp", answer, &at, 1);
    values("xtocp.trailing", answer, &trailing, 1);
    values("textout", ScriptTextOut(dc, &cache, 0, 0, 0, 0, analysis, 0, 0, glyphs, made, steps, 0, offsets), 0, 0);
    values("free", ScriptFreeCache(&cache), 0, 0);
    add_text(cache != 0 ? "cache=kept" : "cache=gone");
    finish();
    values("free.empty", ScriptFreeCache(&cache), 0, 0);
    values("free.null", ScriptFreeCache(0), 0, 0);
}

static void strings(HDC dc) {
    void *string = 0;
    int widths[ROOM], x = 0, at = 0, trailing = 0;
    long answer = ScriptStringAnalyse(dc, TEXT, 5, ROOM, -1, 0x80 | 0x40, 0, 0, 0, 0, 0, 0, &string);
    add_text(string != 0 ? "string=made " : "string=none ");
    values("analyse", answer, 0, 0);
    values("size", 0, ScriptString_pSize(string), 2);
    values("chars", 0, ScriptString_pcOutChars(string), 1);
    bytes("attributes", 0, ScriptString_pLogAttr(string), 5);
    answer = ScriptStringGetLogicalWidths(string, widths);
    values("widths", answer, widths, 5);
    answer = ScriptStringCPtoX(string, 2, 0, &x);
    values("string.cptox", answer, &x, 1);
    answer = ScriptStringXtoCP(string, x + 1, &at, &trailing);
    values("string.xtocp", answer, &at, 1);
    values("string.out", ScriptStringOut(string, 0, 0, 0, 0, 0, 0, 0), 0, 0);
    values("string.free", ScriptStringFree(&string), 0, 0);
    add_text(string != 0 ? "string=kept" : "string=gone");
    finish();
    values("string.free.empty", ScriptStringFree(&string), 0, 0);
    values("string.free.null", ScriptStringFree(0), 0, 0);
    values("analyse.no.out", ScriptStringAnalyse(dc, TEXT, 5, ROOM, -1, 0x80, 0, 0, 0, 0, 0, 0, 0), 0, 0);
}

void entry(void) {
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(0);
    SelectObject(dc, CreateFontW(-26, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0, FACE));
    tables();
    analyse_runs(dc);
    strings(dc);
    ExitProcess(42);
}
