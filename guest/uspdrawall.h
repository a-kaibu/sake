/* ScriptTextOut と ScriptStringOut で描く画素を、選んだ書体で一通り読む部分 (`uspdraw.c`・`uspdrawp.c`)。 */
#include "uspface.h"

static const RECT rect = {10, 6, 60, 30};

static void glyph_runs(const WCHAR *text, int count) {
    static WORD analysis[2] = {5, 0};
    static const int wide[ROOM] = {20, 9, 14, 30};
    void *other = NULL;
    cleared();
    ScriptFreeCache(&cache);
    ScriptShape(dc, &cache, text, count, ROOM, analysis, glyphs, clusters, visible, &made);
    ScriptPlace(dc, &cache, glyphs, made, visible, analysis, steps, offsets, abc);
    DRAW("run", ScriptTextOut(dc, &cache, 5, 4, 0, NULL, analysis, NULL, 0, glyphs, made, steps, NULL, offsets));
    DRAW("run.opaque", ScriptTextOut(dc, &cache, 5, 4, 2, &rect, analysis, NULL, 0, glyphs, made, steps, NULL, offsets));
    DRAW("run.clipped", ScriptTextOut(dc, &cache, 5, 4, 4, &rect, analysis, NULL, 0, glyphs, made, steps, NULL, offsets));
    DRAW("run.both", ScriptTextOut(dc, &cache, 5, 4, 6, &rect, analysis, NULL, 0, glyphs, made, steps, NULL, offsets));
    DRAW("run.wide", ScriptTextOut(dc, &cache, 5, 4, 0, NULL, analysis, NULL, 0, glyphs, made, steps, wide, offsets));
    DRAW("run.uncached", ScriptTextOut(dc, &other, 5, 4, 0, NULL, analysis, NULL, 0, glyphs, made, steps, NULL, offsets));
    put(other ? "made\r\n" : "none\r\n");
    ScriptFreeCache(&other);
    SetBkMode(dc, 1);
    DRAW("run.clear", ScriptTextOut(dc, &cache, 5, 4, 0, NULL, analysis, NULL, 0, glyphs, made, steps, NULL, offsets));
    SetBkMode(dc, 2);
    DRAW("run.no.glyphs", ScriptTextOut(dc, &cache, 5, 4, 0, NULL, analysis, NULL, 0, glyphs, 0, steps, NULL, offsets));
    DRAW("run.no.dc", ScriptTextOut(NULL, &cache, 5, 4, 0, NULL, analysis, NULL, 0, glyphs, made, steps, NULL, offsets));
    DRAW("run.no.array", ScriptTextOut(dc, &cache, 5, 4, 0, NULL, analysis, NULL, 0, NULL, made, steps, NULL, offsets));
    DRAW("run.no.steps", ScriptTextOut(dc, &cache, 5, 4, 0, NULL, analysis, NULL, 0, glyphs, made, NULL, NULL, offsets));
    DRAW("run.no.analysis", ScriptTextOut(dc, &cache, 5, 4, 0, NULL, NULL, NULL, 0, glyphs, made, steps, NULL, offsets));
}

static void string_draws(const WCHAR *text, int count, DWORD flags, int width) {
    void *string = NULL;
    ScriptStringAnalyse(dc, text, count, ROOM, -1, 0x80 | flags, width, NULL, NULL, NULL, NULL, NULL, &string);
    if (string == NULL) {
        put("none\r\n");
        return;
    }
    DRAW("string", ScriptStringOut(string, 5, 4, 0, NULL, 0, 0, 0));
    DRAW("string.both", ScriptStringOut(string, 5, 4, 6, &rect, 0, 0, 0));
    if (flags == 0) {
        DRAW("string.opaque", ScriptStringOut(string, 5, 4, 2, &rect, 0, 0, 0));
        DRAW("string.clipped", ScriptStringOut(string, 5, 4, 4, &rect, 0, 0, 0));
        DRAW("string.chosen", ScriptStringOut(string, 5, 4, 0, NULL, 1, 3, 0));
        DRAW("string.chosen.all", ScriptStringOut(string, 5, 4, 0, NULL, 0, count, 0));
        DRAW("string.chosen.both", ScriptStringOut(string, 5, 4, 6, &rect, 1, 2, 0));
        DRAW("string.disabled", ScriptStringOut(string, 5, 4, 0, NULL, 1, 3, 1));
        DRAW("string.disabled.none", ScriptStringOut(string, 5, 4, 0, NULL, 0, 0, 1));
        SetBkMode(dc, 1);
        DRAW("string.clear", ScriptStringOut(string, 5, 4, 0, NULL, 0, 0, 0));
        DRAW("string.clear.chosen", ScriptStringOut(string, 5, 4, 0, NULL, 1, 3, 0));
        SetBkMode(dc, 2);
        SetTextAlign(dc, 1);
        MoveToEx(dc, 20, 8, NULL);
        DRAW("string.updated", ScriptStringOut(string, 5, 4, 0, NULL, 0, 0, 0));
        where();
        SetTextAlign(dc, 0);
    }
    ScriptStringFree(&string);
}

static void drawn(const struct shown *font) {
    static const WCHAR latin[] = {'A', 'b', '-', 'C', 0}, mixed[] = {'A', 0x3042, ' ', 'f', 0};
    const WCHAR *const text = font->face[0] == 'M' ? mixed : latin;
    glyph_runs(font->face[0] == 'M' ? mixed + 2 : latin, 2);
    string_draws(text, 4, 0, 0);
    string_draws(text, 4, 4, 30);
    string_draws(text, 4, 4, 1);
    string_draws(text, 4, 8, 90);
    string_draws(text, 4, 8, 25);
    DRAW("string.null", ScriptStringOut(NULL, 5, 4, 0, NULL, 0, 0, 0));
}
