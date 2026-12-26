/* 文字の種類 (ScriptItemize) と改行の種類 (ScriptBreak) の表を測るゲスト。
   build.rs (build/usptable.rs) がこの出力から sake の表を作る。 */
#include "uspdomain.h"

/* 改行の種類を見分ける相手。どの種類にも、少なくとも一つが入る。 */
static const WCHAR SIDES[] = {
    'A', '1', ' ', '-', '.', '$', '%', '!', '"', '(', ')', 0x3041, 0x3000, 0x3001, 0x300C, 0x2026, 0x3042, 0xA0, 0xB4, 0x2014,
};
#define COUNT ((int)(sizeof SIDES / sizeof SIDES[0]))
#define KINDS 40
#define LINES ((3 * COUNT + 3) / 4)

/* 文字ごとの改行の種類の見分け: 相手・文字・相手の並びの答え。 */
static DWORD known[KINDS][LINES];
static WCHAR firsts[KINDS];
static int kinds;

/* 並びが同じか。 */
static int alike(const DWORD *first, const DWORD *second, int count) {
    int i;
    for (i = 0; i < count && first[i] == second[i]; i++) {
    }
    return i == count;
}

static int kind_of(WCHAR one, const WORD *analysis) {
    static WCHAR text[3 * COUNT];
    static DWORD now[LINES];
    static int last;
    int i, k;
    if (text[0] == 0) {
        for (i = 0; i < COUNT; i++) {
            text[3 * i] = text[3 * i + 2] = SIDES[i];
        }
    }
    for (i = 0; i < COUNT; i++) {
        text[3 * i + 1] = one;
    }
    if (ScriptBreak(text, 3 * COUNT, analysis, (BYTE *)now) != 0) {
        return -1;
    }
    if (kinds && alike(known[last], now, LINES)) {
        return last;
    }
    for (k = 0; k < kinds; k++) {
        if (alike(known[k], now, LINES)) {
            return last = k;
        }
    }
    if (kinds == KINDS) {
        return -1;
    }
    for (i = 0; i < LINES; i++) {
        known[kinds][i] = now[i];
    }
    firsts[kinds] = one;
    return last = kinds++;
}

/* 文字の向きの種類の見分け: 数字の置き換えを頼んだ区切りで、相手と並べた文字ごとの、数字の扱い (1) か他 (0) かと、最後の数字の種類。 */
#define WAYS 20
#define PARTS 6
static DWORD ways[WAYS][PARTS];
static WCHAR way_firsts[WAYS];
static int way_count;

static int way_of(WCHAR one) {
    static const DWORD control[2] = {0x00010011, 0};
    static const WORD state[2] = {0x0100, 0};
    static WCHAR texts[PARTS][4] = {{0}, {0, '1'}, {'1', 0, '1'}, {'A', 0, '1'}, {'$', 0, '1'}, {'1', 0, 0, '1'}};
    static const int LENGTHS[PARTS] = {1, 2, 3, 3, 3, 4};
    static int last;
    DWORD now[PARTS];
    int i, k, m;
    texts[0][0] = texts[1][0] = texts[2][1] = texts[3][1] = texts[4][1] = texts[5][1] = texts[5][2] = one;
    for (i = 0; i < PARTS; i++) {
        ITEM items[6];
        int found, at = 0;
        if (ScriptItemize(texts[i], LENGTHS[i], 5, control, state, items, &found) != 0) {
            return -1;
        }
        now[i] = 0;
        for (m = 0; m < LENGTHS[i]; m++) {
            at += at + 1 < found && items[at + 1].at <= m;
            now[i] = now[i] << 4 | (items[at].state & 31 ? 1 : 0);
        }
        now[i] = now[i] << 8 | items[at].analysis;
    }
    now[0] &= ~0xFFu;
    if (way_count && alike(ways[last], now, PARTS)) {
        return last;
    }
    for (k = 0; k < way_count; k++) {
        if (alike(ways[k], now, PARTS)) {
            return last = k;
        }
    }
    if (way_count == WAYS) {
        return -1;
    }
    for (i = 0; i < PARTS; i++) {
        ways[way_count][i] = now[i];
    }
    way_firsts[way_count] = one;
    return last = way_count++;
}

static void chars(void) {
    DWORD c, first = 0;
    int script = -1, kind = -1, way = -1;
    for (c = 0; c <= 0x10000; c++) {
        int now_script = -1, now_kind = -1, now_way = -1;
        if (c < 0x10000 && inside[c]) {
            const WCHAR one = (WCHAR)c;
            ITEM items[4];
            int found;
            now_script = ScriptItemize(&one, 1, 4, NULL, NULL, items, &found) == 0 ? items[0].analysis : 0xFFFF;
            now_kind = kind_of(one, &items[0].analysis);
            now_way = way_of(one);
        }
        if (now_script != script || now_kind != kind || now_way != way) {
            if (script >= 0) {
                put("chars ");
                digits(first, 4);
                put(" ");
                digits(c - 1, 4);
                put(" ");
                number(script);
                put(" ");
                number(kind);
                put(" ");
                number(way);
                put("\r\n");
            }
            first = c;
            script = now_script;
            kind = now_kind;
            way = now_way;
        }
    }
}

/* 種類 a の文字の直後の種類 b の文字の答え (ScriptBreak の一バイト)。先頭の文字の答えは種類ごとに一つ。 */
static void pairs(void) {
    static const WORD analysis[2] = {5, 0};
    int a, b;
    BYTE answer[2];
    for (a = 0; a < kinds; a++) {
        put("kind ");
        number(a);
        put(" ");
        digits(firsts[a], 4);
        ScriptBreak(firsts + a, 1, analysis, answer);
        put(" ");
        digits(answer[0], 2);
        put(" ");
        for (b = 0; b < kinds; b++) {
            WCHAR text[2];
            text[0] = firsts[a];
            text[1] = firsts[b];
            ScriptBreak(text, 2, analysis, answer);
            digits(answer[1], 2);
        }
        put("\r\n");
    }
}

/* 向きの種類ごとの見分け。 */
static void directions(void) {
    int k, i;
    for (k = 0; k < way_count; k++) {
        put("way ");
        number(k);
        put(" ");
        digits(way_firsts[k], 4);
        for (i = 0; i < PARTS; i++) {
            put(" ");
            digits(ways[k][i] >> (i ? 0 : 8), i ? 6 : 1);
        }
        put("\r\n");
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    mark_domain();
    chars();
    pairs();
    directions();
    ExitProcess(42);
}
