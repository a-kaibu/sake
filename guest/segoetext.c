/*
 * MessageBox の書体 (欧米版の Segoe UI、品質 5 の ClearType) の、印字できる ASCII の文字の幅と画素。箱の本文は em が 11 画素、
 * 題名の幅は 12 画素の大きさで測る。画素は白い面に黒で描き、白でない画素を一つずつ (列、行、色) 出す。
 */
#include "out.h"
#include "gdi.h"
#include "canvas.h"

IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextExtentPoint32A(HDC dc, const char *text, int len, void *size);
IMPORT BOOL WINAPI TextOutA(HDC dc, int x, int y, const char *s, int len);
IMPORT COLORREF WINAPI SetTextColor(HDC dc, COLORREF color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);

#define TRANSPARENT 1

static void glyph(const CANVAS *c, char letter) {
    static LONG size[2];
    DWORD *pixels = (DWORD *)c->bits;
    int x, y;
    for (x = 0; x < c->width * c->height; x++) {
        pixels[x] = 0xFFFFFFu;
    }
    TextOutA(c->dc, 3, 2, &letter, 1);
    GdiFlush();
    GetTextExtentPoint32A(c->dc, &letter, 1, size);
    put("g ");
    put_hex((DWORD)(BYTE)letter);
    put(" ");
    put_hex((DWORD)size[0]);
    for (y = 0; y < c->height; y++) {
        for (x = 0; x < c->width; x++) {
            DWORD color = pixels[y * c->width + x] & 0xFFFFFFu;
            if (color != 0xFFFFFFu) {
                put(" ");
                put_hex((DWORD)(y << 8 | x));
                put(":");
                put_hex(color);
            }
        }
    }
    put("\r\n");
}

void entry(void) {
    CANVAS c;
    int ppem;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("segoetext: start\r\n");
    c = canvas(24, 20, 32);
    if (c.bits == NULL) {
        ExitProcess(1);
    }
    SetTextColor(c.dc, RGB(0, 0, 0));
    SetBkMode(c.dc, TRANSPARENT);
    for (ppem = 11; ppem <= 12; ppem++) {
        char letter;
        HGDIOBJ made = CreateFontA(-ppem, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "Segoe UI");
        SelectObject(c.dc, made);
        put("size ");
        put_hex((DWORD)ppem);
        put("\r\n");
        for (letter = 0x20; letter < 0x7F; letter++) {
            glyph(&c, letter);
        }
    }
    put("segoetext: exit\r\n");
    ExitProcess(42);
}
