/* ScriptPlace が、グリフの印と文字の種類の番号で、置けるかどうかを読むゲスト。 */
#include "uspface.h"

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

/* 一つの書体の、印と文字の種類の番号の答え。 */
static void kept(const struct shown *font) {
    static const WCHAR text[] = {'(', 'j', 'A', 0x304B, ' ', 0};
    (void)font;
    GetGlyphIndicesW(dc, text, 5, numbers, 0);
    marked();
    unmarked();
    marks[0] = marks[1] = marks[2] = marks[3] = 0x112;
    ScriptFreeCache(&held);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    (void)items;
    (void)found;
    (void)cache;
    chosen(&FACES[2], kept);
    chosen(&FACES[3], kept);
    ExitProcess(42);
}
