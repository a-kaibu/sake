/*
 * UTF-16 の文字列の幅と高さと、最大の幅に収まる字の数を、メモリのフォントと MS ゴシックの三つの面から読むゲスト。
 */
#include "answer.h"
#include "gdi.h"
#include "kzfont.h"

typedef unsigned short WCHAR;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *data, DWORD size, void *reserved, DWORD *count);
IMPORT BOOL WINAPI GetTextExtentPointW(HDC dc, const WCHAR *text, int len, void *size);
IMPORT BOOL WINAPI GetTextExtentPoint32W(HDC dc, const WCHAR *text, int len, void *size);
IMPORT BOOL WINAPI GetTextExtentExPointW(HDC dc, const WCHAR *text, int len, int most, void *fit, void *steps, void *size);
IMPORT int WINAPI SetTextCharacterExtra(HDC dc, int extra);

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

static const WCHAR LETTERS[] = {'A', 'b', '0', ' ', '-', 0x3042, 0x4E9C, 0xFF71, 0x30FB, 0};
/* メモリのフォントにある字だけの文字列。 */
static const WCHAR PLAIN[] = {'A', 'b', '0', ' ', '-', '1', 'B', 'A', '0', 0};

static void extents(HDC dc, const WCHAR *text, int extra) {
    static int fit;
    static const int most[] = {0, 1, 20, 40, 10000, -1};
    DWORD i;
    WRITTEN("point.w", 2, GetTextExtentPointW(dc, text, 5, room));
    WRITTEN("point.w.kana", 2, GetTextExtentPointW(dc, text, 9, room));
    WRITTEN("point.w.none", 2, GetTextExtentPointW(dc, text, 0, room));
    WRITTEN("point32.w", 2, GetTextExtentPoint32W(dc, text, 9, room));
    for (i = 0; i < 6; i++) {
        fit = -7;
        put_hex((DWORD)most[i]);
        put(" ");
        WRITTEN("ex", 16, GetTextExtentExPointW(dc, text, 9, most[i], &fit, room + 2, room));
        words(" fit", &fit, 1);
    }
    WRITTEN("ex.no.fit", 16, GetTextExtentExPointW(dc, text, 9, 20, NULL, room + 2, room));
    WRITTEN("ex.no.steps", 2, GetTextExtentExPointW(dc, text, 9, 20, &fit, NULL, room));
    words(" fit", &fit, 1);
    WRITTEN("ex.empty", 16, GetTextExtentExPointW(dc, text, 0, 20, &fit, room + 2, room));
    words(" fit", &fit, 1);
    if (extra == 0) {
        return;
    }
    SetTextCharacterExtra(dc, extra);
    WRITTEN("extra.point.w", 2, GetTextExtentPointW(dc, text, 5, room));
    WRITTEN("extra.ex", 16, GetTextExtentExPointW(dc, text, 9, 60, &fit, room + 2, room));
    words(" fit", &fit, 1);
    SetTextCharacterExtra(dc, 0);
}

static void all(HDC dc, const WCHAR *text, int extra) {
    extents(dc, text, extra);
    if (text == PLAIN) {
        extents(dc, text, -20);
    }
}

void entry(void) {
    static const struct { const char *title; const char *face; int height; int weight; DWORD charset; } fonts[] = {
        {"memory", "Kikizake 7e471000", -32, 400, 0}, {"memory.sjis", "Kikizake 7e471000", 40, 400, 128}, {"memory.bold", "Kikizake 7e471000", -32, 700, 0},
        {"gothic", "MS Gothic", -16, 400, 128}, {"gothic.ansi", "MS Gothic", -32, 400, 0}, {"pgothic", "MS PGothic", -12, 400, 128}, {"pgothic.big", "MS PGothic", -33, 700, 128}, {"ui", "MS UI Gothic", 20, 400, 128},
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
        all(dc, fonts[i].face[0] == 'M' ? LETTERS : PLAIN, 3);
        SelectObject(dc, old);
        DeleteObject(font);
    }
    put("# null\r\n");
    all(NULL, LETTERS, 0);
    put("# other\r\n");
    all((HDC)GetStockObject(WHITE_BRUSH), LETTERS, 0);
    ExitProcess(42);
}
