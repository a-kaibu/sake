/* SCRIPT_CACHE がグリフの幅をどの DC で測って覚えるかを、カラーの面の DC と、面を選んでいない DC と、NULL の DC で読むゲスト。 */
#include "uspface.h"

IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT LONG WINAPI ScriptGetFontProperties(HDC dc, void **cache, void *properties);

static HDC bare;
static WORD numbers[5];
static void *held;
/* グリフに付ける SCRIPT_VISATTR。 */
static WORD marks[4];

/* グリフの番号の列 `which` (`numbers` の中の番号の十進の字) を置いて、答えと進みと余白を書く。 */
static void placed(const char *name, HDC from, const char *which, int *sides) {
    WORD analysis[2] = {5, 0};
    WORD chosen_glyphs[4];
    int count = 0, k;
    LONG answer;
    cleared();
    for (; which[count] != 0; count++) {
        chosen_glyphs[count] = numbers[which[count] - '0'];
        visible[count] = marks[count];
    }
    SetLastError(MARK);
    answer = ScriptPlace(from, &held, chosen_glyphs, count, visible, analysis, steps, offsets, sides);
    put(name);
    put(" ");
    put(which);
    put(": ");
    digits((DWORD)answer, 8);
    put(" ");
    number((int)GetLastError());
    put(" |");
    for (k = 0; k < count; k++) {
        put(" ");
        number(steps[k]);
    }
    put(" |");
    for (k = 0; k < 3; k++) {
        put(" ");
        number(abc[k]);
    }
    put(" | ");
    number(offsets[0]);
    put("\r\n");
}

static void fresh(const char *title) {
    ScriptFreeCache(&held);
    put("## ");
    put(title);
    put("\r\n");
}

/* グリフの列に付いた印で変わる答え。ScriptShape の付ける印は 0x112。 */
static void marked(void) {
    static const WORD MARKS[][2] = {
        {0x112, 0x112}, {0x12, 0x12}, {0x112, 0x12}, {0x12, 0x112}, {0x102, 0x102}, {0x100, 0x100}, {0x110, 0x110}, {0x122, 0x122}, {0x132, 0x132}, {0x152, 0x152}, {0x142, 0x142}, {0x112, 0x102}, {0x112, 0x122}, {0x112, 0x162}, {0x102, 0x112}, {0x54, 0x54}, {0x154, 0x154}, {0, 0}, {0x312, 0x312}, {0x8112, 0x8112}, {0x11F, 0x111},
    };
    DWORD i;
    fresh("marked");
    for (i = 0; i < sizeof MARKS / sizeof MARKS[0]; i++) {
        marks[0] = MARKS[i][0];
        marks[1] = MARKS[i][1];
        digits(marks[0], 4);
        put(" ");
        digits(marks[1], 4);
        put(" ");
        placed("color", dc, "01", abc);
    }
    for (i = 0; i < 16; i++) {
        static const WORD BLANKS[] = {0x12, 0x14, 0x54, 0};
        static const char *const ROWS[] = {"4", "44", "40", "04"};
        marks[0] = marks[1] = BLANKS[i % 4];
        digits(marks[0], 4);
        put(" ");
        placed("blank", dc, ROWS[i / 4], abc);
    }
}

/* 文字の種類の数 (ScriptGetProperties)。 */
#define SCRIPTS 225

/* 印の無いグリフを置ける文字の種類の番号。 */
static void unmarked(void) {
    int script;
    fresh("unmarked");
    for (script = 0; script < SCRIPTS; script++) {
        WORD analysis[2] = {(WORD)script, 0};
        marks[0] = 0x12;
        cleared();
        if (ScriptPlace(dc, &held, numbers, 1, marks, analysis, steps, offsets, abc) == 0) {
            put(" ");
            number(script);
        }
    }
    put("\r\n");
}

/* 高さ `height` の字の幅を ScriptStringAnalyse に測らせる。 */
static HGDIOBJ analysed(int height) {
    static const WCHAR letter[] = {'j', 0};
    HGDIOBJ font = CreateFontA(height, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, "MS PGothic");
    void *string = NULL;
    SelectObject(bare, font);
    ScriptStringAnalyse(bare, letter, 1, ROOM, -1, 0x80, 0, NULL, NULL, NULL, NULL, NULL, &string);
    ScriptStringFree(&string);
    return font;
}

/* ScriptStringAnalyse の測った書体の幅が、他の書体をいくつも測った後にも残るか。 */
static void lasting(HGDIOBJ font) {
    static const int OTHERS[] = {0, 1, 7, 33, 79};
    DWORD i;
    for (i = 0; i < sizeof OTHERS / sizeof OTHERS[0]; i++) {
        HGDIOBJ first = analysed(-60 - (int)i), other;
        int k;
        for (k = 0; k < OTHERS[i]; k++) {
            other = analysed(-100 - k);
            SelectObject(bare, font);
            DeleteObject(other);
        }
        SelectObject(bare, font);
        SelectObject(dc, first);
        number(OTHERS[i]);
        put(" ");
        placed("color", dc, "1", abc);
        ScriptFreeCache(&held);
        SelectObject(dc, font);
        DeleteObject(first);
    }
}

/* 書体の持つグリフの前後の番号の幅。`from` は SCRIPT_CACHE を作るときに選んでいる書体、`other` は後で選ぶ書体。 */
static void past(const char *title, HGDIOBJ from, HGDIOBJ other, const WORD *asked, int count) {
    const HGDIOBJ before = SelectObject(dc, from);
    WORD kept_numbers[5];
    BYTE properties[16];
    int i;
    for (i = 0; i < 5; i++) {
        kept_numbers[i] = numbers[i];
    }
    fresh(title);
    *(DWORD *)properties = 16;
    ScriptGetFontProperties(dc, &held, properties);
    for (i = 4; i < 16; i += 2) {
        digits(*(WORD *)(properties + i), 4);
        put(" ");
    }
    put("\r\n");
    SelectObject(dc, other);
    for (i = 0; i < count; i++) {
        numbers[0] = asked[i];
        digits(asked[i], 4);
        put(" ");
        placed("past", dc, "0", abc);
    }
    ScriptFreeCache(&held);
    for (i = 0; i < 5; i++) {
        numbers[i] = kept_numbers[i];
    }
    SelectObject(dc, before);
}

static void kept(const struct shown *font) {
    static const WCHAR text[] = {'(', 'j', 'A', 0x304B, ' ', 0};
    static WORD analysis[2] = {5, 0};
    void *string = NULL, *second = NULL;
    HGDIOBJ same = GetCurrentObject(dc, 6), old = SelectObject(bare, same), other;
    (void)font;
    GetGlyphIndicesW(dc, text, 5, numbers, 0);
    marked();
    unmarked();
    marks[0] = marks[1] = marks[2] = marks[3] = 0x112;
    fresh("shaped");
    ScriptShape(dc, &held, text, 1, ROOM, analysis, glyphs, clusters, visible, &made);
    placed("null", NULL, "0", abc);
    fresh("color");
    placed("color", dc, "0", abc);
    placed("null", NULL, "0", abc);
    placed("null", NULL, "1", abc);
    placed("null", NULL, "01", abc);
    placed("color", dc, "1", abc);
    placed("null", NULL, "10", abc);
    fresh("bare");
    placed("bare", bare, "0", abc);
    placed("color", dc, "0", abc);
    placed("color", dc, "1", abc);
    placed("bare", bare, "1", abc);
    placed("bare", bare, "2", abc);
    placed("color", dc, "2", abc);
    placed("color", dc, "3", abc);
    fresh("middle");
    placed("color", dc, "021", abc);
    placed("bare", bare, "2", abc);
    placed("null", NULL, "2", abc);
    fresh("unasked");
    placed("color", dc, "1", NULL);
    placed("bare", bare, "1", abc);
    fresh("other");
    placed("color", dc, "0", abc);
    other = CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, FACES[0].face);
    SelectObject(dc, other);
    placed("changed", dc, "0", abc);
    placed("changed", dc, "1", abc);
    placed("changed", dc, "12", abc);
    SelectObject(dc, same);
    DeleteObject(other);
    placed("color", dc, "1", abc);
    fresh("units");
    ScriptShape(dc, &held, text, 1, ROOM, analysis, glyphs, clusters, visible, &made);
    cleared();
    ANSWER("same", ScriptShape(NULL, &held, text, 1, ROOM, analysis, glyphs, clusters, visible, &made));
    ANSWER("other", ScriptShape(NULL, &held, text + 1, 1, ROOM, analysis, glyphs, clusters, visible, &made));
    ANSWER("both", ScriptShape(NULL, &held, text, 2, ROOM, analysis, glyphs, clusters, visible, &made));
    fresh("strings");
    placed("color", dc, "0", abc);
    ScriptStringAnalyse(bare, text + 1, 1, ROOM, -1, 0x80, 0, NULL, NULL, NULL, NULL, NULL, &string);
    ScriptStringFree(&string);
    placed("null", NULL, "1", abc);
    placed("color", dc, "1", abc);
    fresh("shared");
    placed("color", dc, "0", abc);
    ScriptPlace(bare, &second, numbers + 1, 1, marks, analysis, steps, offsets, abc);
    placed("null", NULL, "1", abc);
    ScriptFreeCache(&held);
    placed("bare", bare, "0", abc);
    ScriptFreeCache(&held);
    ScriptFreeCache(&second);
    placed("bare", bare, "0", abc);
    fresh("ahead");
    placed("color", dc, "0", abc);
    placed("null", NULL, "2", abc);
    placed("null", NULL, "1", abc);
    placed("null", NULL, "3", abc);
    fresh("lasting");
    lasting(same);
    {
        static const WORD FEW[] = {0, 1, 2, 3, 5, 13, 14, 15, 16, 63, 64, 100, 0x4000, 0xFFFF}, MANY[] = {0, 1, 3, 14, 15, 63, 64, 17000, 18900, 20900, 21000, 22000, 0x5FFF, 0x7FFF, 0xFFFE, 0xFFFF};
        other = CreateFontA(-20, 0, 0, 0, 400, 0, 0, 0, 0, 0, 0, 0, 0, FACES[0].face);
        past("few", other, other, FEW, sizeof FEW / sizeof FEW[0]);
        past("many", same, same, MANY, sizeof MANY / sizeof MANY[0]);
        past("few.many", other, same, MANY, sizeof MANY / sizeof MANY[0]);
        past("many.few", same, other, MANY, sizeof MANY / sizeof MANY[0]);
        DeleteObject(other);
    }
    ScriptFreeCache(&held);
    SelectObject(bare, old);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    bare = CreateCompatibleDC(NULL);
    (void)items;
    (void)found;
    (void)cache;
    chosen(&FACES[2], kept);
    chosen(&FACES[3], kept);
    ExitProcess(42);
}
