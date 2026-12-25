/*
 * 文字列の描画のゲスト (`textoutw.c`・`textoutg.c`・`textpace.c`) が共に使う、描く先と書体の用意と、描いた画素の読み取り。
 */
#include "answer.h"
#include "gdi.h"
#include "kzfont.h"

typedef unsigned short WCHAR;

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *data, DWORD size, void *reserved, DWORD *count);
IMPORT BOOL WINAPI ExtTextOutW(HDC dc, int x, int y, UINT options, const RECT *rect, const WCHAR *text, UINT count, const int *dx);
IMPORT BOOL WINAPI ExtTextOutA(HDC dc, int x, int y, UINT options, const RECT *rect, const char *text, UINT count, const int *dx);
IMPORT BOOL WINAPI TextOutW(HDC dc, int x, int y, const WCHAR *text, int count);
IMPORT DWORD WINAPI GetGlyphIndicesW(HDC dc, const WCHAR *text, int count, WORD *out, DWORD flags);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT UINT WINAPI SetTextAlign(HDC dc, UINT align);
IMPORT int WINAPI SetTextCharacterExtra(HDC dc, int extra);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *at);

#define WIDE 112
#define TALL 40
#define GROUND 0x00C0A080u

static const WCHAR plain[] = {'A', 'b', '0', '-', 0};

static DWORD *bits;
static HDC dc;

static inline void ground(void) {
    DWORD i;
    for (i = 0; i < WIDE * TALL; i++) {
        bits[i] = GROUND;
    }
}

/* 変わった画素の数と範囲と、全ての画素を混ぜた値。 */
static inline void seen(void) {
    DWORD hash = 0x811C9DC5u, changed = 0, i;
    int left = WIDE, top = TALL, right = 0, bottom = 0;
    DWORD row[6];
    for (i = 0; i < WIDE * TALL; i++) {
        const int x = (int)(i % WIDE), y = (int)(i / WIDE);
        hash = (hash ^ bits[i]) * 0x01000193u;
        if (bits[i] == GROUND) {
            continue;
        }
        changed++;
        left = x < left ? x : left;
        right = x >= right ? x + 1 : right;
        top = y < top ? y : top;
        bottom = y >= bottom ? y + 1 : bottom;
    }
    row[0] = changed;
    row[1] = (DWORD)left;
    row[2] = (DWORD)top;
    row[3] = (DWORD)right;
    row[4] = (DWORD)bottom;
    row[5] = hash;
    words(" seen", row, 6);
}

static inline void where(void) {
    POINT at;
    GetCurrentPositionEx(dc, &at);
    words(" at", &at, 2);
}

#define DRAW(name, call) do { ground(); ANSWER(name, call); seen(); } while (0)

/* 描く先の 32 ビットの面と、書き手のメモリのフォントと、文字と背景の色を用意する。 */
static void readied(void) {
    static BITMAPINFOHEADER header = {40, WIDE, -TALL, 1, 32, 0, 0, 0, 0, 0, 0};
    void *memory;
    DWORD count;
    AddFontMemResourceEx(FONT_OS2, (DWORD)sizeof(FONT_OS2), NULL, &count);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &header, DIB_RGB_COLORS, &memory, NULL, 0));
    bits = memory;
    SetTextColor(dc, RGB(200, 30, 60));
    SetBkColor(dc, RGB(250, 240, 90));
}

struct shown {
    const char *title;
    const char *face;
    int height;
    int weight;
    DWORD charset;
};

/* 書体を選んで見出しを書き、`draws` を呼んで、書体を戻す。 */
static inline void chosen(const struct shown *font, void (*draws)(const struct shown *font)) {
    HGDIOBJ made = CreateFontA(font->height, 0, 0, 0, font->weight, 0, 0, 0, font->charset, 0, 0, 0, 0, font->face);
    HGDIOBJ old = SelectObject(dc, made);
    put("# ");
    put(font->title);
    put("\r\n");
    draws(font);
    SelectObject(dc, old);
    DeleteObject(made);
}
