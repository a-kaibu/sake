/*
 * GetFontLanguageInfo の答えを、面・大きさ・太さ・文字集合と、書き手のフォントに足した詰め幅の表 (kern) の形ごとに読むゲスト。
 */
#include "textout.h"

IMPORT DWORD WINAPI GetFontLanguageInfo(HDC dc);
IMPORT DWORD WINAPI GetFontData(HDC dc, DWORD table, DWORD offset, void *out, DWORD size);

static const char *const FACES[] = {"Kikizake 7e471000", "MS Gothic", "MS PGothic", "MS UI Gothic"};

/* 詰め幅の表の、形の番号と向きの印と組の数。 */
struct kern {
    const char *title;
    DWORD tables;
    DWORD coverage;
    DWORD pairs;
    /* 二つ目の表 (形 0 の一組) の有無。 */
    DWORD second;
};

static unsigned char room[sizeof FONT_OS2 + 16 + 64];

static void big(DWORD at, DWORD value, int bytes) {
    while (bytes-- > 0) {
        room[at++] = (unsigned char)(value >> (bytes * 8));
    }
}

/* 書き手のフォントに詰め幅の表 kern を足し、名前の終わりの字を `mark` にして登録する。 */
static void kerned(const struct kern *kern, char mark) {
    const DWORD tables = 10, head = 12 + tables * 16, end = (DWORD)sizeof FONT_OS2 + 16;
    DWORD i, before = 0, count;
    for (i = 0; i < tables; i++) {
        const unsigned char *entry = FONT_OS2 + 12 + i * 16;
        const DWORD later = before != 0 || entry[0] > 'k';
        const DWORD to = 12 + (i + later) * 16;
        const DWORD offset = ((DWORD)entry[8] << 24 | (DWORD)entry[9] << 16 | (DWORD)entry[10] << 8 | entry[11]) + 16;
        DWORD k;
        if (later && before == 0) {
            before = 12 + i * 16;
        }
        for (k = 0; k < 16; k++) {
            room[to + k] = entry[k];
        }
        big(to + 8, offset, 4);
    }
    for (i = 0; i < 12; i++) {
        room[i] = FONT_OS2[i];
    }
    big(4, tables + 1, 2);
    big(10, (tables + 1) * 16 - 128, 2);
    for (i = head; i < sizeof FONT_OS2; i++) {
        room[i + 16] = FONT_OS2[i];
    }
    for (i = head + 16; i + 16 < end; i++) {
        static const unsigned char NAME[] = {0, '7', 0, 'e', 0, '4', 0, '7', 0, '1', 0, '0', 0, '0', 0, '0'};
        DWORD k = 0;
        while (k < 16 && room[i + k] == NAME[k]) {
            k++;
        }
        if (k == 16) {
            room[i + 15] = (unsigned char)mark;
        }
    }
    big(before, 0x6B65726E, 4);
    big(before + 4, 0, 4);
    big(before + 8, end, 4);
    big(before + 12, 4 + kern->tables * (14 + kern->pairs * 6), 4);
    for (i = end; i < sizeof room; i++) {
        room[i] = 0;
    }
    big(end + 2, kern->tables, 2);
    big(end + 6, 14 + kern->pairs * 6, 2);
    big(end + 8, kern->coverage, 2);
    big(end + 10, kern->pairs, 2);
    big(end + 12, kern->pairs == 0 ? 0 : 6, 2);
    big(end + 18, 1, 2);
    big(end + 20, 2, 2);
    big(end + 22, 0xFFF0, 2);
    if (kern->second) {
        const DWORD next = end + 18 + kern->pairs * 6;
        big(before + 12, 4 + 20 + 14 + kern->pairs * 6, 4);
        big(next, 0, 2);
        big(next + 2, 20, 2);
        big(next + 4, 1, 2);
        big(next + 6, 1, 2);
        big(next + 8, 6, 2);
        big(next + 14, 1, 2);
        big(next + 16, 2, 2);
        big(next + 18, 0xFFF0, 2);
    }
    ANSWER("add", AddFontMemResourceEx(room, (DWORD)sizeof room, NULL, &count) != NULL);
}

static void told(const char *face, int height, int weight, DWORD charset, DWORD quality) {
    DWORD row[3];
    HGDIOBJ made = CreateFontA(height, 0, 0, 0, weight, 0, 0, 0, charset, 0, 0, quality, 0, face);
    HGDIOBJ old = SelectObject(dc, made);
    row[0] = GetFontLanguageInfo(dc);
    row[1] = GetFontData(dc, 0x6E72656B, 0, NULL, 0);
    row[2] = GetLastError();
    words("info", row, 3);
    SelectObject(dc, old);
    DeleteObject(made);
}

void entry(void) {
    static const struct kern KERNS[] = {{"one pair", 1, 1, 1, 0}, {"no pairs", 1, 1, 0, 0}, {"no tables", 0, 0, 0, 0}, {"vertical", 1, 0, 1, 0}, {"minimum", 1, 3, 1, 0}, {"cross", 1, 5, 1, 0}, {"format 2", 1, 0x201, 1, 0}, {"empty then pair", 2, 1, 0, 1}, {"format 2 then pair", 2, 0x201, 1, 1}, {"pair out of count", 1, 1, 0, 1}, {"format 1", 1, 0x101, 1, 0}};
    static const int HEIGHTS[] = {-9, -12, -26, 0, 40, -300};
    static const DWORD CHARSETS[] = {0, 1, 128};
    char named[] = "Kikizake 7e471000";
    DWORD f, h, c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    ANSWER("stock", GetFontLanguageInfo(dc));
    ANSWER("null", GetFontLanguageInfo(NULL));
    ANSWER("other", GetFontLanguageInfo((HDC)GetStockObject(0)));
    SetLastError(MARK);
    for (f = 0; f < sizeof FACES / sizeof FACES[0]; f++) {
        put("# ");
        put(FACES[f]);
        put("\r\n");
        for (h = 0; h < 6; h++) {
            for (c = 0; c < 3; c++) {
                told(FACES[f], HEIGHTS[h], 400, CHARSETS[c], 0);
                told(FACES[f], HEIGHTS[h], 700, CHARSETS[c], 4);
            }
        }
    }
    for (f = 0; f < sizeof KERNS / sizeof KERNS[0]; f++) {
        named[16] = (char)('a' + f);
        put("# ");
        put(KERNS[f].title);
        put("\r\n");
        kerned(KERNS + f, named[16]);
        told(named, -26, 400, 0, 0);
        told(named, -26, 700, 0, 4);
        told(named, -26, 400, 128, 0);
        told(named, 40, 400, 1, 0);
    }
    ExitProcess(42);
}
