/*
 * 字の前後の隙間 (ABC) が、選んだ面の画素の深さとフォントの品質で変わることを読むゲスト。
 */
#include "textout.h"
#include "number.h"

IMPORT BOOL WINAPI GetCharABCWidthsW(HDC dc, UINT first, UINT last, void *out);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

static const WCHAR LETTERS[] = {'A', 'b', 'f', 'j', '(', ' ', '1', 0xA6, 0x3041, 0x304B, 0x4E9C, 0};

/* 番号の並びを一行で書く。 */
static void sides(const char *name) {
    int abc[3];
    int i;
    put(name);
    for (i = 0; LETTERS[i] != 0; i++) {
        abc[0] = abc[1] = abc[2] = -99;
        put(GetCharABCWidthsW(dc, LETTERS[i], LETTERS[i], abc) ? " " : " x");
        number(abc[0]);
        put(",");
        number(abc[1]);
        put(",");
        number(abc[2]);
    }
    put("\r\n");
}

static HGDIOBJ surface(WORD depth) {
    static struct { BITMAPINFOHEADER header; DWORD colors[256]; } info;
    void *memory;
    info.header.size = 40;
    info.header.width = 16;
    info.header.height = -16;
    info.header.planes = 1;
    info.header.bit_count = depth;
    return CreateDIBSection(dc, &info.header, DIB_RGB_COLORS, &memory, NULL, 0);
}

static void surfaces(void) {
    static const struct { const char *name; WORD depth; } DEPTHS[] = {{"32", 32}, {"8", 8}, {"24", 24}, {"16", 16}, {"32.again", 32}, {"1", 1}, {"4", 4}};
    HGDIOBJ first = NULL;
    DWORD i;
    sides("none");
    for (i = 0; i < sizeof DEPTHS / sizeof DEPTHS[0]; i++) {
        HGDIOBJ made = surface(DEPTHS[i].depth);
        HGDIOBJ old = SelectObject(dc, made);
        first = first == NULL ? old : first;
        sides(DEPTHS[i].name);
        SelectObject(dc, first);
        DeleteObject(made);
    }
    sides("back");
}

/* 別の DC に書体を選んで読む。 */
static void other(const char *name, HDC another, HGDIOBJ font) {
    HDC memory = dc;
    HGDIOBJ old;
    dc = another;
    old = SelectObject(dc, font);
    sides(name);
    SelectObject(dc, old);
    dc = memory;
}

void entry(void) {
    static const struct { const char *title; const char *face; int height; int weight; DWORD quality; } FONTS[] = {
        {"memory", "Kikizake 7e471000", -26, 400, 0}, {"gothic.16", "MS Gothic", -16, 400, 0}, {"gothic.32", "MS Gothic", -32, 400, 0},
        {"pgothic", "MS PGothic", -26, 400, 0}, {"pgothic.plain", "MS PGothic", -26, 400, 3}, {"pgothic.gray", "MS PGothic", -26, 400, 4}, {"pgothic.clear", "MS PGothic", -26, 400, 5},
        {"ui.bold", "MS UI Gothic", -40, 700, 0}, {"ui.bold.plain", "MS UI Gothic", -40, 700, 3},
        {"ui.bold.gray", "MS UI Gothic", -40, 700, 4}, {"memory.gray", "Kikizake 7e471000", -26, 400, 4}, {"memory.bold", "Kikizake 7e471000", -26, 700, 0}, {"gothic.200", "MS Gothic", -200, 400, 0},
    };
    HDC colored, screen;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    colored = dc;
    dc = CreateCompatibleDC(NULL);
    for (i = 0; i < sizeof FONTS / sizeof FONTS[0]; i++) {
        HGDIOBJ font = CreateFontA(FONTS[i].height, 0, 0, 0, FONTS[i].weight, 0, 0, 0, 128, 0, 0, FONTS[i].quality, 0, FONTS[i].face);
        HGDIOBJ old = SelectObject(dc, font);
        put("# ");
        put(FONTS[i].title);
        put("\r\n");
        surfaces();
        other("colored", colored, font);
        screen = GetDC(NULL);
        other("screen", screen, font);
        ReleaseDC(NULL, screen);
        SelectObject(dc, old);
        DeleteObject(font);
    }
    ExitProcess(42);
}
