/* ScriptItemize・ScriptBreak・ScriptApplyDigitSubstitution の答えと、断る引数のゲスト。 */
#include "uspdomain.h"

static ITEM items[400];
static int found;

static const WCHAR SOME[] = {
    'A', 'b', '1', '2', ' ', ' ', '-', '.', ',', '(', ')', '/', ':', '$', '%', '!', '\'', '"', '?', '[', ']', 0x3042, 0x304B, 0x3041,
    0x30A2, 0x30FC, 0x4E9C, 0x5B57, 0x3000, 0x3000, 0x3001, 0x3002, 0x300C, 0x300D, 0xFF21, 0xFF11, 0xFF01, 0xFF08, 0xFF09, 0xFF71, 0xE9,
    0xD7, 0xB2, 0xA0, 0xA0, 0xAD, '\n', '\r', '\t', 0x0C, 0x2026, 0x2015, 0x2606, 0x2014, 0x201C, 0x201D, 0x0416, 0x03B1, 0x2500, 0,
};
#define KINDS ((int)(sizeof SOME / sizeof SOME[0]))

static void listed(void) {
    int i;
    for (i = 0; i < found; i++) {
        number(items[i].at);
        put(".");
        digits(items[i].analysis, 2);
        if (items[i].state) {
            put(".");
            digits(items[i].state, 2);
        }
        put(",");
    }
    number(items[found].at);
    put(".");
    digits(items[found].analysis, 2);
    put(" ");
}

static void random_texts(void) {
    int k, i, m;
    WCHAR text[16];
    BYTE part[16];
    for (k = 0; k < 500; k++) {
        const int len = 1 + (int)next(12);
        for (i = 0; i < len; i++) {
            text[i] = SOME[next(KINDS)];
            text[i] = i && next(5) == 0 ? text[i - 1] : text[i];
            digits(text[i], 4);
        }
        put(" ");
        digits((DWORD)ScriptItemize(text, len, len + 1, NULL, NULL, items, &found), 1);
        put(" ");
        listed();
        for (i = 0; i < found; i++) {
            const int size = items[i + 1].at - items[i].at;
            ScriptBreak(text + items[i].at, size, &items[i].analysis, part);
            for (m = 0; m < size; m++) {
                digits(part[m], 1);
            }
        }
        put(" ");
        put("\r\n");
    }
}

/* 空白と制御文字の全ての並び (四文字)。 */
static void mixes(const WCHAR *kinds, int count) {
    int k, i, left;
    WCHAR text[4];
    for (k = 0; k < count * count * count * count; k++) {
        for (i = 0, left = k; i < 4; i++, left /= count) {
            text[i] = kinds[left % count];
            digits(text[i], 4);
        }
        put(" ");
        ScriptItemize(text, 4, 5, NULL, NULL, items, &found);
        listed();
        put("\r\n");
    }
}

/* 範囲の全ての文字を、性質の違う文字で挟んだときの区切り (塊ごとにまとめた値)。 */
static void every_char(void) {
    static const WCHAR SIDES[] = {'A', '1', ' ', '(', 0x3042, 0x4E9C, 0x3000, 0xA0, '\n', 0x2026};
    DWORD c, hash = 0x811C9DC5u, count = 0;
    WCHAR text[30];
    int i;
    for (i = 0; i < 10; i++) {
        text[3 * i + 1] = SIDES[i];
        text[3 * i + 2] = i % 3 == 2 ? ' ' : SIDES[i];
    }
    for (c = 0; c < 0x10000; c++) {
        if (inside[c]) {
            for (i = 0; i < 10; i++) {
                text[3 * i] = (WCHAR)c;
            }
            ScriptItemize(text, 30, 40, NULL, NULL, items, &found);
            for (i = 0; i <= found; i++) {
                hash = (hash ^ (DWORD)(items[i].at << 8 | items[i].analysis)) * 0x01000193u;
            }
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
}

static void itemize_edges(void) {
    static const WCHAR text[] = {'A', ' ', '1', 0x3042};
    static const DWORD control[2] = {0, 0};
    static const WORD state[1] = {0};
    int room;
    ANSWER("item.no.text", ScriptItemize(NULL, 4, 8, NULL, NULL, items, &found));
    shown(" found", &found, 1);
    ANSWER("item.no.chars", ScriptItemize(text, 0, 8, NULL, NULL, items, &found));
    ANSWER("item.negative", ScriptItemize(text, -1, 8, NULL, NULL, items, &found));
    ANSWER("item.no.items", ScriptItemize(text, 4, 8, NULL, NULL, NULL, &found));
    ANSWER("item.no.found", ScriptItemize(text, 4, 8, NULL, NULL, items, NULL));
    for (room = 0; room < 6; room += room == 3 ? 2 : 1) {
        found = -7;
        ANSWER("item.room", ScriptItemize(text, 4, room, NULL, NULL, items, &found));
        shown(" found", &found, 1);
    }
    ANSWER("item.control", ScriptItemize(text, 4, 8, control, NULL, items, &found));
    listed();
    put("\r\n");
    ANSWER("item.state", ScriptItemize(text, 4, 8, NULL, state, items, &found));
    listed();
    put("\r\n");
    ANSWER("item.both", ScriptItemize(text, 4, 8, control, state, items, &found));
    listed();
    put("\r\n");
}

/* 数字の置き換えを頼んだときの区切り。 */
static void digit_items(void) {
    static const DWORD SUBSTITUTES[][2] = {
        {0x00090009, 1}, {0x00110009, 1}, {0x00110009, 0}, {0x00110009, 2}, {0x00110009, 3}, {0x00010009, 0}, {0x00010009, 2}, {0x00110009, 4},
    };
    static const WCHAR TEXTS[][9] = {
        {'A', 'b', '1', '2', ' ', 0x3042, 0, 0, 0}, {'1', '2', '.', '3', 'A', 0, 0, 0, 0}, {0x3042, '3', 0x4E9C, ' ', '4', '-', 0xFF11, 0, 0}, {'\n', '5', ' ', 'z', 0, 0, 0, 0, 0},
    };
    DWORD k, t;
    for (k = 0; k < sizeof SUBSTITUTES / sizeof SUBSTITUTES[0]; k++) {
        DWORD control[2] = {0, 0xEEEEEEEE};
        WORD state[2] = {0, 0xEEEE};
        ANSWER("digits", ScriptApplyDigitSubstitution(SUBSTITUTES[k], control, state));
        words(" control", control, 2);
        digits(state[0], 4);
        put(" ");
        digits(state[1], 4);
        put("\r\n");
        for (t = 0; t < sizeof TEXTS / sizeof TEXTS[0]; t++) {
            int len = 0;
            while (TEXTS[t][len]) {
                len++;
            }
            digits((DWORD)ScriptItemize(TEXTS[t], len, 12, control, state, items, &found), 8);
            put(" ");
            listed();
            put("\r\n");
        }
    }
    {
        DWORD control[2] = {0xEEEEEEEE, 0xEEEEEEEE};
        WORD state[2] = {0xEEEE, 0xEEEE};
        ANSWER("digits.full", ScriptApplyDigitSubstitution(SUBSTITUTES[2], control, state));
        words(" control", control, 2);
        words(" state", state, 1);
        ANSWER("digits.no.control", ScriptApplyDigitSubstitution(SUBSTITUTES[0], NULL, state));
        ANSWER("digits.no.state", ScriptApplyDigitSubstitution(SUBSTITUTES[0], control, NULL));
        ANSWER("digits.locale", ScriptApplyDigitSubstitution(NULL, control, state));
        words(" control", control, 2);
        words(" state", state, 1);
    }
}

/* SCRIPT_CONTROL と SCRIPT_STATE を渡したときの区切り。 */
static void settled_texts(void) {
    static const WCHAR CHARS[] = {
        'A', 'b', '1', '2', '3', ' ', ' ', '.', ',', ':', '/', '-', '+', '$', '%', '(', '!', '\n', '\r', '\t', 0x1F, 0x1C, 0x0B, 0x0C, 0x85, 0, 0x01,
        0x3042, 0x4E9C, 0x3000, 0xA0, 0xAD, 0xFF11, 0xFF0B, 0xB2, 0xB0,
    };
    static const DWORD CONTROLS[] = {0, 9, 9, 0x00010011, 0x00010001, 0x11, 0, 0x00010011, 0x00010011};
    static const WORD STATES[] = {0, 0, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0x0100, 0};
    int k, i, set, count;
    for (k = 0; k < 170; k++) {
        const int len = 1 + (int)next(8);
        WCHAR text[8];
        for (i = 0; i < len; i++) {
            text[i] = CHARS[next(k % 3 ? 16 : sizeof CHARS / sizeof CHARS[0])];
            text[i] = k % 3 == 1 && i == 0 ? CHARS[17 + next(10)] : text[i];
            digits(text[i], 4);
        }
        for (set = 0; set < 9; set++) {
            const DWORD control[2] = {CONTROLS[set], 0};
            const WORD state[2] = {STATES[set], 0};
            const LONG hr = ScriptItemize(text, len, 12, set == 6 ? NULL : control, set == 7 ? NULL : state, items, &count);
            put(hr == 0 ? " " : "!");
            for (i = 0; hr == 0 && i <= count; i++) {
                number(items[i].at);
                put(".");
                digits(items[i].analysis, 2 + 2 * (items[i].analysis > 0xFF));
                put(".");
                digits(items[i].state, 1 + 3 * (items[i].state > 0xF));
                put(i < count ? "," : "");
            }
        }
        put("\r\n");
    }
}

/* 数字と、数字に続く記号と、間に挟まる文字の全ての並び (四文字) を、数字の置き換えを頼んで区切る。 */
static void directed_mixes(const WCHAR *kinds, int count) {
    static const DWORD control[2] = {0x00010011, 0};
    static const WORD state[2] = {0x0100, 0};
    int k, i, left;
    WCHAR text[4];
    for (k = 0; k < count * count * count * count; k++) {
        for (i = 0, left = k; i < 4; i++, left /= count) {
            text[i] = kinds[left % count];
            digits(text[i], 4);
        }
        put(" +");
        ScriptItemize(text, 4, 5, control, state, items, &found);
        listed();
        put("\r\n");
    }
}

static void break_edges(void) {
    static const WCHAR text[] = {'A', ' ', 'b'};
    static const WORD analysis[2] = {5, 0};
    BYTE part[4] = {0xEE, 0xEE, 0xEE, 0xEE};
    ANSWER("break", ScriptBreak(text, 3, analysis, part));
    words(" attributes", part, 1);
    ANSWER("break.no.text", ScriptBreak(NULL, 3, analysis, part));
    ANSWER("break.no.chars", ScriptBreak(text, 0, analysis, part));
    ANSWER("break.negative", ScriptBreak(text, -1, analysis, part));
    ANSWER("break.no.analysis", ScriptBreak(text, 3, NULL, part));
    ANSWER("break.no.out", ScriptBreak(text, 3, analysis, NULL));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    itemize_edges();
    break_edges();
    digit_items();
    random_texts();
    settled_texts();
    {
        static const WCHAR blanks[] = {' ', 0x3000, 0xA0, 'A', '\n'}, controls[] = {0, '\n', ' ', '1'}, silent[] = {1, 0, 0x7F, '\t'};
        mixes(blanks, 5);
        mixes(controls, 4);
        mixes(silent, 4);
    }
    {
        static const WCHAR signs[] = {'1', '+', '.', '$', 1}, breaks[] = {'2', 0x3042, ' ', '\n', 1}, wides[] = {0xFF11, '%', '-', '3'};
        directed_mixes(signs, 5);
        directed_mixes(breaks, 5);
        directed_mixes(wides, 4);
    }
    mark_domain();
    every_char();
    ExitProcess(42);
}
