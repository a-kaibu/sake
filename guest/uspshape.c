/* ScriptShape (文字からグリフ) と ScriptPlace (グリフの置き方) の答えと、断る引数のゲスト。 */
#include "uspface.h"
#include "uspdomain.h"

static void shape(const char *name, HDC with, void **which, const WCHAR *text, int count, int room, WORD *analysis) {
    cleared();
    ANSWER(name, ScriptShape(with, which, text, count, room, analysis, glyphs, clusters, visible, &made));
    shown(" made", &made, 1);
    put(" glyphs: ");
    shorts(glyphs, 4);
    shorts(clusters, 4);
    shorts(visible, 4);
    put("\r\n");
}

static void place(const char *name, HDC with, void **which, int count, WORD *analysis) {
    ANSWER(name, ScriptPlace(with, which, glyphs, count, visible, analysis, steps, offsets, abc));
    put(" steps: ");
    row(steps, 4);
    row(offsets, 8);
    row(abc, 3);
    put("\r\n");
}

static void edges(void) {
    static const WCHAR text[] = {'A', 'b', ' '};
    WORD analysis[2] = {5, 0};
    void *other = NULL;
    shape("shape.uncached", NULL, &other, text, 3, ROOM, analysis);
    shape("shape", dc, &cache, text, 3, ROOM, analysis);
    place("place", dc, &cache, 3, analysis);
    shape("shape.cached", NULL, &cache, text, 3, ROOM, analysis);
    place("place.cached", NULL, &cache, 3, analysis);
    place("place.uncached", NULL, &other, 3, analysis);
    place("place.makes", dc, &other, 3, analysis);
    put(other ? "made\r\n" : "none\r\n");
    ANSWER("free", ScriptFreeCache(&other));
    put(other ? "kept\r\n" : "gone\r\n");
    ANSWER("free.empty", ScriptFreeCache(&other));
    shape("shape.short", dc, &cache, text, 3, 2, analysis);
    shape("shape.one.short", dc, &cache, text, 1, 0, analysis);
    shape("shape.no.chars", dc, &cache, text, 0, ROOM, analysis);
    shape("shape.negative", dc, &cache, text, -1, ROOM, analysis);
    shape("shape.no.text", dc, &cache, NULL, 3, ROOM, analysis);
    shape("shape.no.analysis", dc, &cache, text, 3, ROOM, NULL);
    shape("shape.no.cache", dc, NULL, text, 3, ROOM, analysis);
    cleared();
    ANSWER("shape.no.glyphs", ScriptShape(dc, &cache, text, 3, ROOM, analysis, NULL, clusters, visible, &made));
    ANSWER("shape.no.clusters", ScriptShape(dc, &cache, text, 3, ROOM, analysis, glyphs, NULL, visible, &made));
    ANSWER("shape.no.visible", ScriptShape(dc, &cache, text, 3, ROOM, analysis, glyphs, clusters, NULL, &made));
    ANSWER("shape.no.made", ScriptShape(dc, &cache, text, 3, ROOM, analysis, glyphs, clusters, visible, NULL));
    shape("shape.again", dc, &cache, text, 3, ROOM, analysis);
    place("place.no.glyphs.counted", dc, &cache, 0, analysis);
    ANSWER("place.no.steps", ScriptPlace(dc, &cache, glyphs, 3, visible, analysis, NULL, offsets, abc));
    ANSWER("place.no.offsets", ScriptPlace(dc, &cache, glyphs, 3, visible, analysis, steps, NULL, abc));
    ANSWER("place.no.abc", ScriptPlace(dc, &cache, glyphs, 3, visible, analysis, steps, offsets, NULL));
    ANSWER("place.no.visible", ScriptPlace(dc, &cache, glyphs, 3, NULL, analysis, steps, offsets, abc));
    ANSWER("place.no.glyphs", ScriptPlace(dc, &cache, NULL, 3, visible, analysis, steps, offsets, abc));
    ANSWER("place.no.analysis", ScriptPlace(dc, &cache, glyphs, 3, visible, NULL, steps, offsets, abc));
    analysis[0] = 0x8005;
    shape("shape.no.index", dc, &cache, text, 3, ROOM, analysis);
    place("place.no.index", dc, &cache, 3, analysis);
    analysis[0] = 0;
    shape("shape.undefined", dc, &cache, text, 3, ROOM, analysis);
    place("place.undefined", dc, &cache, 3, analysis);
    {
        static const WCHAR digit[] = {'1', 'A'};
        analysis[0] = 4;
        shape("shape.no.digits", dc, &cache, digit, 2, ROOM, analysis);
        shape("shape.no.digits.short", dc, &cache, digit, 2, 1, analysis);
        ANSWER("place.negative", ScriptPlace(dc, &cache, glyphs, -1, visible, analysis, steps, offsets, abc));
        ANSWER("place.no.cache", ScriptPlace(dc, NULL, glyphs, 3, visible, analysis, steps, offsets, abc));
        ANSWER("free.null", ScriptFreeCache(NULL));
    }
}

/* どの文字も同じグリフにする文字の種類か (他の番号は、書体の表や合成の要る文字の種類)。 */
static int simple(int script) {
    static const BYTE LAST[][2] = {{0, 17}, {20, 22}, {25, 25}, {33, 33}, {40, 40}, {45, 45}, {56, 56}, {64, 64}, {67, 71}, {73, 73}, {76, 76}, {80, 82}, {85, 85}, {87, 93}};
    DWORD i;
    for (i = 0; i < sizeof LAST / sizeof LAST[0]; i++) {
        if (script >= LAST[i][0] && script <= LAST[i][1]) {
            return 1;
        }
    }
    return 0;
}

/* 文字の種類と SCRIPT_STATE を替えたときのグリフと進み。前と違う答えだけを書く。 */
static void scripts(void) {
    static const WCHAR text[] = {'A', '1', ' ', '(', 0x3042, 0x4E9C, 0x3000, 0xA0, '\n', 0xFF11};
    static const WORD STATES[] = {0, 0x0100, 0x0102};
    HGDIOBJ old = SelectObject(dc, CreateFontA(-26, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0, "MS PGothic"));
    DWORD before = 0;
    int script, k, i;
    ScriptFreeCache(&cache);
    for (script = 0; script < 0x60; script++) {
        if (!simple(script)) {
            continue;
        }
        for (k = 0; k < 3; k++) {
            WORD analysis[2];
            DWORD hash = 0x811C9DC5u;
            analysis[0] = (WORD)script;
            analysis[1] = STATES[k];
            cleared();
            hash = (hash ^ (DWORD)ScriptShape(dc, &cache, text, 10, ROOM, analysis, glyphs, clusters, visible, &made)) * 0x01000193u;
            hash = (hash ^ (DWORD)ScriptPlace(dc, &cache, glyphs, 10, visible, analysis, steps, offsets, abc)) * 0x01000193u;
            for (i = 0; i < 10; i++) {
                hash = (hash ^ (glyphs[i] | (DWORD)visible[i] << 16)) * 0x01000193u;
                hash = (hash ^ (DWORD)(steps[i] << 16 | clusters[i])) * 0x01000193u;
            }
            hash = (hash ^ (DWORD)abc[0]) * 0x01000193u;
            hash = (hash ^ (DWORD)abc[2]) * 0x01000193u;
            if (hash != before) {
                put("script ");
                number(script);
                put(" ");
                number(k);
                put(" ");
                digits(hash, 8);
                put("\r\n");
                before = hash;
            }
        }
    }
    DeleteObject(SelectObject(dc, old));
}

/* 同じフォントと違うフォントの SCRIPT_CACHE を、順に手放したときの最後のエラー。 */
static void freed(void) {
    static const WCHAR text[] = {'A'};
    static void *caches[4];
    WORD analysis[2] = {5, 0};
    HGDIOBJ old;
    int i;
    for (i = 0; i < 2; i++) {
        ScriptShape(dc, caches + i, text, 1, ROOM, analysis, glyphs, clusters, visible, &made);
    }
    old = SelectObject(dc, CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, FACES[0].face));
    ScriptShape(dc, caches + 2, text, 1, ROOM, analysis, glyphs, clusters, visible, &made);
    DeleteObject(SelectObject(dc, old));
    old = SelectObject(dc, CreateFontA(-31, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, FACES[0].face));
    ScriptShape(dc, caches + 3, text, 1, ROOM, analysis, glyphs, clusters, visible, &made);
    DeleteObject(SelectObject(dc, old));
    put(caches[0] == caches[1] ? "same " : "other ");
    put(caches[0] == caches[2] ? "same " : "other ");
    put(caches[0] == caches[3] ? "same\r\n" : "other\r\n");
    for (i = 0; i < 4; i++) {
        ANSWER("freed", ScriptFreeCache(caches + i));
    }
}

/* 項目に分けて、項目ごとに答えと、文字ごとのグリフ・見え方・進みと、並び全体の余白を一行で書く。 */
static void itemized(const WCHAR *text, int len) {
    int i, m;
    ScriptItemize(text, len, ROOM, NULL, NULL, items, &found);
    for (i = 0; i < found; i++) {
        const WCHAR *part = text + items[i].at;
        const int size = items[i + 1].at - items[i].at;
        LONG shaped, placed = 1;
        cleared();
        shaped = ScriptShape(dc, &cache, part, size, ROOM, &items[i].analysis, glyphs, clusters, visible, &made);
        if (shaped == 0) {
            placed = ScriptPlace(dc, &cache, glyphs, made, visible, &items[i].analysis, steps, offsets, abc);
        }
        for (m = 0; m < size; m++) {
            digits(part[m], 4);
        }
        put(" ");
        put_hex((DWORD)shaped);
        put(" ");
        put_hex((DWORD)placed);
        put(" ");
        if (shaped == 0) {
            shorts(glyphs, made);
            shorts(clusters, size);
            for (m = 0; m < made; m++) {
                digits(visible[m], 3);
                put(offsets[2 * m] || offsets[2 * m + 1] ? "!" : ",");
            }
            put(" ");
            row(steps, made);
            row(abc, 3);
        }
        put("\r\n");
    }
}

static void random_items(const struct shown *font) {
    static const WCHAR SOME[] = {
        'A', 'b', 'f', 'i', '1', '2', ' ', ' ', '-', '.', ',', '(', ')', '/', 'V', 'W', 'j', '\n', 0x3042, 0x304B, 0x3041, 0x30A2, 0x30FC,
        0x4E9C, 0x5B57, 0x3000, 0x3001, 0x3002, 0x300C, 0x300D, 0xFF21, 0xFF08, 0xFF71, 0xFF9E, 0x2015, 0x2026, 0xA5,
    };
    WCHAR text[8];
    int k, i;
    ScriptFreeCache(&cache);
    for (k = 0; k < 60; k++) {
        const int len = 1 + (int)next(6);
        for (i = 0; i < len; i++) {
            text[i] = SOME[next(font->face[0] == 'M' ? sizeof SOME / sizeof SOME[0] : 18)];
        }
        itemized(text, len);
    }
    for (i = 0; i < 0x100; i = i == 0x20 ? 0x7F : i == 0x82 ? 0x9F : i + 1) {
        text[0] = (WCHAR)i;
        itemized(text, 1);
    }
    text[0] = 0x3042;
    itemized(text, 1);
    text[0] = 0xB2;
    itemized(text, 1);
}

/* 制御文字の種類の部分と他の種類の部分での、制御文字と他の字のグリフ。 */
static void controls_of(const struct shown *font) {
    static const WORD KINDS[] = {23, 5, 0};
    static const WCHAR OTHERS[] = {0x20, 'A', 0x7F, 0x80, 0x85, 0x9F, 0xA0, 0x3042, 0x4E9C, 0x3000};
    int k, i;
    (void)font;
    ScriptFreeCache(&cache);
    for (k = 0; k < 3; k++) {
        WORD analysis[2] = {0, 0};
        analysis[0] = KINDS[k];
        put("controls ");
        number(KINDS[k]);
        for (i = 0; i < 0x20 + (int)(sizeof OTHERS / sizeof OTHERS[0]); i++) {
            const WCHAR text[2] = {(WCHAR)(i < 0x20 ? i : OTHERS[i - 0x20]), 'A'};
            cleared();
            ScriptShape(dc, &cache, text, 2, ROOM, analysis, glyphs, clusters, visible, &made);
            put(" ");
            digits(glyphs[0], 4);
            put("/");
            digits(visible[0], 3);
            put(",");
            digits(visible[1], 3);
        }
        put("\r\n");
    }
}

/* 範囲の全ての文字の答え (塊ごとにまとめた値)。 */
static void every_char(void) {
    DWORD c, hash = 0x811C9DC5u, count = 0;
    HGDIOBJ old = SelectObject(dc, CreateFontA(-26, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0, "MS PGothic"));
    ScriptFreeCache(&cache);
    for (c = 0; c < 0x10000; c++) {
        if (inside[c]) {
            const WCHAR one = (WCHAR)c;
            ScriptItemize(&one, 1, 4, NULL, NULL, items, &found);
            hash = (hash ^ (DWORD)ScriptShape(dc, &cache, &one, 1, ROOM, &items[0].analysis, glyphs, clusters, visible, &made)) * 0x01000193u;
            hash = (hash ^ (DWORD)ScriptPlace(dc, &cache, glyphs, made, visible, &items[0].analysis, steps, offsets, abc)) * 0x01000193u;
            hash = (hash ^ (glyphs[0] | (DWORD)visible[0] << 16)) * 0x01000193u;
            hash = (hash ^ (DWORD)steps[0]) * 0x01000193u;
            hash = (hash ^ (DWORD)abc[0]) * 0x01000193u;
            hash = (hash ^ (DWORD)abc[1]) * 0x01000193u;
            hash = (hash ^ (DWORD)abc[2]) * 0x01000193u;
            count++;
        }
        if ((c & 0xFFF) == 0xFFF && count) {
            put("block ");
            digits(c >> 12, 1);
            put(" ");
            number((int)count);
            put(" ");
            digits(hash, 8);
            put("\r\n");
            count = 0;
        }
    }
    DeleteObject(SelectObject(dc, old));
}

void entry(void) {
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    {
        HGDIOBJ old = SelectObject(dc, CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, FACES[0].face));
        freed();
        edges();
        DeleteObject(SelectObject(dc, old));
    }
    for (i = 0; i < 4; i++) {
        chosen(&FACES[i], random_items);
    }
    for (i = 0; i < 2; i++) {
        chosen(&FACES[i], controls_of);
    }
    scripts();
    mark_domain();
    every_char();
    ExitProcess(42);
}
