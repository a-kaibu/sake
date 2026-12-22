/*
 * 文字の幅と ABC の幅を、A と W の文字の範囲とグリフの番号で、メモリのフォントと MS ゴシックの三つの面から読むゲスト。
 */
#include "answer.h"
#include "gdi.h"
#include "kzfont.h"

typedef unsigned short WCHAR;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *data, DWORD size, void *reserved, DWORD *count);
IMPORT BOOL WINAPI GetCharWidthA(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidthW(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidth32W(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidthFloatA(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidthFloatW(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharWidthI(HDC dc, UINT first, UINT count, const WORD *glyphs, void *out);
IMPORT BOOL WINAPI GetCharABCWidthsA(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharABCWidthsW(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharABCWidthsFloatA(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharABCWidthsFloatW(HDC dc, UINT first, UINT last, void *out);
IMPORT BOOL WINAPI GetCharABCWidthsI(HDC dc, UINT first, UINT count, const WORD *glyphs, void *out);

#define ROOM 0x2000

static DWORD room[ROOM];

static void out_words(const char *name, DWORD count) {
    DWORD used = count;
    while (used > 0 && room[used - 1] == 0xEEEEEEEEu) {
        used--;
    }
    words(name, room, used);
}

/* 答えと最後のエラーと、書かれた語。 */
#define WRITTEN(name, count, call) do { untouched(room, (count) + 2); ANSWER(name, call); out_words(" out", (count) + 2); } while (0)

typedef BOOL(WINAPI *Ranged)(HDC, UINT, UINT, void *);

static const struct { const char *name; Ranged call; DWORD each; int wide; } RANGED[] = {
    {"width.a", GetCharWidthA, 1, 0}, {"width.w", GetCharWidthW, 1, 1}, {"width32.a", GetCharWidth32A, 1, 0}, {"width32.w", GetCharWidth32W, 1, 1},
    {"widthf.a", GetCharWidthFloatA, 1, 0}, {"widthf.w", GetCharWidthFloatW, 1, 1},
    {"abc.a", GetCharABCWidthsA, 3, 0}, {"abc.w", GetCharABCWidthsW, 3, 1}, {"abcf.a", GetCharABCWidthsFloatA, 3, 0}, {"abcf.w", GetCharABCWidthsFloatW, 3, 1},
};

/* 機械の面に無い字 (Windows は機械につないだ別のフォントの字を使う) を含む範囲。 */
enum { ANY = 0, OUTSIDE = 1, LONE_LEAD = 2 };

static void ranges(HDC dc, UINT linked) {
    static const UINT wide[][3] = {{0x41, 0x45, ANY}, {0x20, 0x20, ANY}, {0x3042, 0x3046, ANY}, {0x4E9C, 0x4E9D, ANY}, {0xFF71, 0xFF72, ANY}, {0x00E9, 0x00EA, ANY}, {0x0E01, 0x0E02, OUTSIDE}, {0x45, 0x41, ANY}, {0xFFFE, 0xFFFF, OUTSIDE}, {0xFFFF, 0x10000, OUTSIDE}, {0x10041, 0x10042, ANY}, {0x1E, 0x20, OUTSIDE}, {0x7F, 0x81, OUTSIDE}};
    static const UINT narrow[][3] = {{0x41, 0x45, ANY}, {0x20, 0x20, ANY}, {0x82A0, 0x82A2, ANY}, {0xB1, 0xB2, ANY}, {0xE9, 0xEA, LONE_LEAD}, {0x45, 0x41, ANY}, {0xFF, 0x100, ANY}, {0x1E, 0x20, OUTSIDE}, {0x7F, 0x81, OUTSIDE}, {0xA0, 0xA1, ANY}, {0xFD, 0xFF, ANY}, {0x8540, 0x8541, ANY}, {0x1241, 0x1242, ANY}};
    DWORD k, i;
    for (k = 0; k < sizeof RANGED / sizeof RANGED[0]; k++) {
        const DWORD count = RANGED[k].wide ? sizeof wide / sizeof wide[0] : sizeof narrow / sizeof narrow[0];
        for (i = 0; i < count; i++) {
            const UINT first = RANGED[k].wide ? wide[i][0] : narrow[i][0];
            const UINT last = RANGED[k].wide ? wide[i][1] : narrow[i][1];
            if (linked & (RANGED[k].wide ? wide[i][2] : narrow[i][2])) {
                continue;
            }
            put_hex(first);
            put(" ");
            put_hex(last);
            put(" ");
            WRITTEN(RANGED[k].name, 24, RANGED[k].call(dc, first, last, room));
        }
    }
}

static void numbers(HDC dc) {
    static const WORD some[] = {1, 0, 3, 5, 0xFFFF, 14, 15};
    WRITTEN("widthi.list", 8, GetCharWidthI(dc, 0, 4, some, room));
    WRITTEN("widthi.first", 8, GetCharWidthI(dc, 1, 4, NULL, room));
    WRITTEN("widthi.beyond", 8, GetCharWidthI(dc, 0, 7, some, room));
    WRITTEN("widthi.none", 8, GetCharWidthI(dc, 0, 0, some, room));
    WRITTEN("abci.list", 24, GetCharABCWidthsI(dc, 0, 4, some, room));
    WRITTEN("abci.first", 24, GetCharABCWidthsI(dc, 1, 4, NULL, room));
    WRITTEN("abci.beyond", 24, GetCharABCWidthsI(dc, 0, 7, some, room));
    WRITTEN("abci.none", 24, GetCharABCWidthsI(dc, 0, 0, some, room));
}

static void all(HDC dc, UINT linked) {
    ranges(dc, linked);
    numbers(dc);
}

void entry(void) {
    static const struct { const char *title; const char *face; int height; int weight; DWORD charset; UINT linked; } fonts[] = {
        {"memory", "Kikizake 7e471000", -32, 400, 0, ANY}, {"memory.sjis", "Kikizake 7e471000", 40, 400, 128, ANY}, {"memory.bold", "Kikizake 7e471000", -32, 700, 0, ANY},
        {"gothic", "MS Gothic", -16, 400, 128, OUTSIDE | LONE_LEAD}, {"gothic.ansi", "MS Gothic", -32, 400, 0, OUTSIDE}, {"pgothic", "MS PGothic", -12, 400, 128, OUTSIDE | LONE_LEAD}, {"pgothic.big", "MS PGothic", -33, 700, 128, OUTSIDE | LONE_LEAD}, {"ui", "MS UI Gothic", 20, 400, 128, OUTSIDE | LONE_LEAD},
    };
    HDC dc;
    DWORD count, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    AddFontMemResourceEx(FONT_OS2, (DWORD)sizeof(FONT_OS2), NULL, &count);
    dc = CreateCompatibleDC(NULL);
    for (i = 0; i < sizeof fonts / sizeof fonts[0]; i++) {
        HGDIOBJ font = CreateFontA(fonts[i].height, 0, 0, 0, fonts[i].weight, 0, 0, 0, fonts[i].charset, 0, 0, 0, 0, fonts[i].face);
        HGDIOBJ old = SelectObject(dc, font);
        put("# ");
        put(fonts[i].title);
        put("\r\n");
        all(dc, fonts[i].linked);
        SelectObject(dc, old);
        DeleteObject(font);
    }
    put("# null\r\n");
    all(NULL, ANY);
    put("# other\r\n");
    all((HDC)GetStockObject(WHITE_BRUSH), ANY);
    ExitProcess(42);
}
