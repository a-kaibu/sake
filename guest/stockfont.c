/*
 * 点の文字の標準のフォント (OEM_FIXED_FONT・SYSTEM_FONT・SYSTEM_FIXED_FONT) の寸法と文字の幅と TextOutA・ExtTextOutA の画素。
 * 16 ビットの SkiFree は、得点の欄を OEM_FIXED_FONT で描く。画素は 32 ビットの語ごとの FNV-1a の値で出す。
 */
#include "out.h"
#include "gdi.h"
#include "canvas.h"

IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextMetricsW(HDC dc, void *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI GetTextExtentExPointA(HDC dc, const char *text, int len, int most, int *fit, int *partial, void *size);
IMPORT BOOL WINAPI GetCharWidth32A(HDC dc, unsigned first, unsigned last, int *widths);
IMPORT int WINAPI GetTextFaceA(HDC dc, int size, char *face);
IMPORT int WINAPI SetTextCharacterExtra(HDC dc, int extra);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT BOOL WINAPI ExtTextOutA(HDC dc, int x, int y, UINT options, const RECT *rect, const char *s, UINT len, const int *dx);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT UINT WINAPI SetTextAlign(HDC dc, UINT align);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *at);

#define TRANSPARENT 1
#define OPAQUE 2
#define TA_UPDATECP 1
#define TA_RIGHT 2
#define TA_CENTER 6
#define TA_BOTTOM 8
#define TA_BASELINE 24
#define ETO_OPAQUE 2
#define ETO_CLIPPED 4

static const char SAMPLE[] = "Dist: 1,234m W|g_~";

static void words(const char *name, const void *data, int bytes) {
    const BYTE *at = (const BYTE *)data;
    int i;
    put(name);
    put("=");
    for (i = 0; i < bytes; i++) {
        put_hex(at[i]);
        put(i % 16 == 15 ? "\r\n  " : " ");
    }
    put("\r\n");
}

static void metrics(const CANVAS *c) {
    static BYTE narrow[56];
    static BYTE wide[60];
    static char face[32];
    LONG size[2] = {0, 0};
    int partial[sizeof SAMPLE];
    int fit = -1;
    SetLastError(0x5A);
    put("metrics ");
    put_hex((DWORD)GetTextMetricsA(c->dc, narrow));
    put_hex((DWORD)GetTextMetricsW(c->dc, wide));
    put(" error=");
    put_hex(GetLastError());
    put(" face ");
    put_hex((DWORD)GetTextFaceA(c->dc, sizeof face, face));
    put(" ");
    put(face);
    put("\r\n");
    words("narrow", narrow, 53);
    words("wide", wide, 57);
    put("extent ");
    put_hex((DWORD)GetTextExtentPoint32A(c->dc, SAMPLE, sizeof SAMPLE - 1, size));
    put(" ");
    put_hex((DWORD)size[0]);
    put(" ");
    put_hex((DWORD)size[1]);
    put(" ");
    put_hex((DWORD)GetTextExtentExPointA(c->dc, SAMPLE, sizeof SAMPLE - 1, 60, &fit, partial, size));
    put(" ");
    put_hex((DWORD)fit);
    put(" ");
    put_hex((DWORD)partial[4]);
    put("\r\n");
}

static void widths(const CANVAS *c) {
    static int each[256];
    int i;
    put("widths ");
    put_hex((DWORD)GetCharWidth32A(c->dc, 0, 255, each));
    for (i = 0; i < 256; i++) {
        put(i % 16 == 0 ? "\r\n  " : " ");
        put_hex((DWORD)each[i]);
    }
    put("\r\n");
}

/*
 * 文字を一つずつ同じ位置に描いた画素の値と、その文字の幅。フォントに無い制御文字と 0x80 は、機械にあるフォントの中から Windows が選んだ別の
 * フォントの字になるので除く。
 */
static void letters(const CANVAS *c, int first) {
    int i;
    put("letters");
    SetTextColor(c->dc, RGB(255, 255, 255));
    SetBkMode(c->dc, TRANSPARENT);
    for (i = first; i < 256; i++) {
        char text = (char)i;
        LONG size[2] = {0, 0};
        if (i == 0x80) {
            continue;
        }
        wash(c, 0);
        TextOutA(c->dc, 3, 2, &text, 1);
        GetTextExtentPoint32A(c->dc, &text, 1, size);
        put(i % 8 == 0 ? "\r\n  " : " ");
        put_hex(digest(c));
        put(":");
        put_hex((DWORD)size[0]);
    }
    put("\r\n");
}

/* 932 の 2 バイトの文字 (他のコードページでは二つの文字) を一つずつ描いた画素の値と幅。 */
static void pairs(const CANVAS *c) {
    static const char TEXT[] = "\x82\xa0\x83\x41\x8a\xbf\x8e\x9a\x81\x40\x81\xa0\x82\x60\x88\x9f\x98\x9f\xea\xa4";
    unsigned int i;
    put("pairs");
    for (i = 0; i + 1 < sizeof TEXT; i += 2) {
        LONG size[2] = {0, 0};
        wash(c, 0);
        TextOutA(c->dc, 3, 2, TEXT + i, 2);
        GetTextExtentPoint32A(c->dc, TEXT + i, 2, size);
        put(" ");
        put_hex(digest(c));
        put(":");
        put_hex((DWORD)size[0]);
    }
    put("\r\n");
}

static void drawn(const CANVAS *c, const char *name, BOOL result) {
    DWORD error = GetLastError();
    POINT at = {0, 0};
    GetCurrentPositionEx(c->dc, &at);
    put(name);
    put(" ");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put(" at ");
    put_hex((DWORD)at.x);
    put(" ");
    put_hex((DWORD)at.y);
    put(" ");
    put_hex(digest(c));
    put("\r\n");
}

static void ready(const CANVAS *c, int mode, UINT align, int extra) {
    wash(c, 1);
    SetTextColor(c->dc, RGB(0x30, 0xC0, 0x10));
    SetBkColor(c->dc, RGB(0xE0, 0x20, 0x90));
    SetBkMode(c->dc, mode);
    SetTextAlign(c->dc, align);
    SetTextCharacterExtra(c->dc, extra);
    MoveToEx(c->dc, 9, 5, NULL);
    SetLastError(0x5A);
}

static void strings(const CANVAS *c) {
    static const RECT box = {20, 6, 90, 17};
    static const int steps[] = {9, 3, 12, 8, 0, 20};
    ready(c, TRANSPARENT, 0, 0);
    drawn(c, "clear", TextOutA(c->dc, 5, 4, SAMPLE, sizeof SAMPLE - 1));
    ready(c, OPAQUE, 0, 0);
    drawn(c, "opaque", TextOutA(c->dc, 5, 4, SAMPLE, sizeof SAMPLE - 1));
    ready(c, OPAQUE, 0, 0);
    drawn(c, "outside", TextOutA(c->dc, -13, -5, SAMPLE, sizeof SAMPLE - 1));
    ready(c, OPAQUE, 0, 0);
    drawn(c, "empty", TextOutA(c->dc, 5, 4, SAMPLE, 0));
    ready(c, OPAQUE, TA_RIGHT, 0);
    drawn(c, "right", TextOutA(c->dc, 110, 4, "Time", 4));
    ready(c, OPAQUE, TA_CENTER | TA_BASELINE, 0);
    drawn(c, "center", TextOutA(c->dc, 60, 20, "Speed", 5));
    ready(c, OPAQUE, TA_BOTTOM, 0);
    drawn(c, "bottom", TextOutA(c->dc, 8, 24, "Style", 5));
    ready(c, OPAQUE, TA_UPDATECP, 0);
    drawn(c, "update", TextOutA(c->dc, 60, 20, "Style", 5));
    ready(c, OPAQUE, 0, 3);
    drawn(c, "extra", TextOutA(c->dc, 4, 4, "Style", 5));
    ready(c, TRANSPARENT, 0, -2);
    drawn(c, "tight", TextOutA(c->dc, 4, 4, "Style", 5));
    ready(c, OPAQUE, 0, 0);
    drawn(c, "box", ExtTextOutA(c->dc, 10, 4, ETO_OPAQUE | ETO_CLIPPED, &box, SAMPLE, sizeof SAMPLE - 1, NULL));
    ready(c, TRANSPARENT, 0, 0);
    drawn(c, "box.fill", ExtTextOutA(c->dc, 10, 4, ETO_OPAQUE, &box, "", 0, NULL));
    ready(c, TRANSPARENT, 0, 0);
    drawn(c, "box.clip", ExtTextOutA(c->dc, 10, 4, ETO_CLIPPED, &box, SAMPLE, sizeof SAMPLE - 1, NULL));
    ready(c, OPAQUE, 0, 0);
    drawn(c, "steps", ExtTextOutA(c->dc, 10, 4, 0, NULL, "Speed!", 6, steps));
    ready(c, TRANSPARENT, 0, 0);
    drawn(c, "steps.clear", ExtTextOutA(c->dc, 10, 4, 0, NULL, "Speed!", 6, steps));
    SetTextAlign(c->dc, 0);
    SetTextCharacterExtra(c->dc, 0);
}

void entry(void) {
    static const int STOCK[] = {10, 13, 16};
    CANVAS c;
    CANVAS small;
    unsigned int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("stockfont: start\r\n");
    c = canvas(128, 28, 32);
    small = canvas(20, 24, 32);
    for (i = 0; i < sizeof STOCK / sizeof STOCK[0]; i++) {
        put("font ");
        put_hex((DWORD)STOCK[i]);
        put("\r\n");
        SelectObject(c.dc, GetStockObject(STOCK[i]));
        SelectObject(small.dc, GetStockObject(STOCK[i]));
        metrics(&c);
        widths(&c);
        letters(&small, STOCK[i] == 10 ? 0 : 32);
        pairs(&small);
        strings(&c);
    }
    put("stockfont: end\r\n");
    ExitProcess(42);
}
