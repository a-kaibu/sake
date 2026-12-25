/*
 * DrawEdge (対角線でない縁) の描く画素と、BF_ADJUST の書き戻す長方形と、戻り値。8x8 のビットマップの 1,1 を左上にした長方形に描き、
 * 画素を色の文字で書く。6x6 で縁の 16 通り × 辺の 16 通り × 塗り方の 4 通り (普通・BF_SOFT・BF_FLAT・BF_MONO) × BF_MIDDLE の有無。
 * 続けて幅と高さが -1 から 3 の長方形と、BF_ADJUST の無い旗。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "winlog.h"

IMPORT HGDIOBJ WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT BOOL WINAPI DrawEdge(HDC dc, RECT *rect, UINT edge, UINT flags);
IMPORT DWORD WINAPI GetSysColor(int index);
IMPORT HDC WINAPI GetDC(HWND hwnd);

#define SIDE 8
#define BF_MIDDLE 0x0800u
#define BF_SOFT 0x1000u
#define BF_ADJUST 0x2000u
#define BF_FLAT 0x4000u
#define BF_MONO 0x8000u

/* 使われうる系の色の番号と、その文字。同じ色の番号は先の文字になる。 */
static const int INDICES[] = {5, 6, 15, 16, 20, 21, 22};
static const char LETTERS[] = "wfbshdl";
static DWORD colors[7];

static char letter(DWORD color) {
    int i;
    for (i = 0; i < 7; i++) {
        if (colors[i] == color) {
            return LETTERS[i];
        }
    }
    return '.';
}

static void one(HDC dc, HBRUSH ground, UINT edge, UINT flags, int width, int height) {
    RECT all = {0, 0, SIDE, SIDE};
    RECT rect = {1, 1, 1 + width, 1 + height};
    char line[SIDE * SIDE + 1];
    BOOL got;
    int x, y;
    FillRect(dc, &all, ground);
    got = DrawEdge(dc, &rect, edge, flags);
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            line[y * SIDE + x] = letter(GetPixel(dc, x, y));
        }
    }
    line[SIDE * SIDE] = 0;
    put_value("e", edge);
    put_value(" f", flags);
    put_value(" r", (DWORD)got);
    put_rect("", &rect);
    put(" ");
    put(line);
    put("\r\n");
}

void entry(void) {
    static const UINT STYLES[] = {0, BF_SOFT, BF_FLAT, BF_MONO};
    HDC screen, dc;
    HBRUSH ground;
    UINT edge, sides, style, middle;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    screen = GetDC(NULL);
    dc = CreateCompatibleDC(screen);
    SelectObject(dc, CreateCompatibleBitmap(screen, SIDE, SIDE));
    ground = CreateSolidBrush(0x00FF00FFu);
    for (i = 0; i < 7; i++) {
        colors[i] = GetSysColor(INDICES[i]);
        put_value("color", (DWORD)INDICES[i]);
        put_value(" is", colors[i]);
        put("\r\n");
    }
    for (edge = 0; edge < 16; edge++) {
        for (style = 0; style < 4; style++) {
            for (sides = 0; sides < 16; sides++) {
                for (middle = 0; middle < 2; middle++) {
                    one(dc, ground, edge, sides | STYLES[style] | (middle ? BF_MIDDLE : 0) | BF_ADJUST, SIDE - 2, SIDE - 2);
                }
            }
        }
    }
    /* 狭いか裏返しの長方形 */
    {
        static const UINT EDGES[] = {5, 6, 9, 10};
        static const UINT SIDES[] = {1, 2, 4, 8, 3, 12, 15};
        int width, height, e, side;
        for (width = -1; width < 4; width++) {
            for (height = -1; height < 4; height++) {
                for (e = 0; e < 4; e++) {
                    for (side = 0; side < 7; side++) {
                        put_value("w", (DWORD)width);
                        put_value(" h", (DWORD)height);
                        put(" ");
                        one(dc, ground, EDGES[e], SIDES[side] | BF_MIDDLE | BF_ADJUST, width, height);
                    }
                }
            }
        }
    }
    /* BF_ADJUST の無いとき */
    {
        static const UINT EDGES[] = {0, 1, 5, 9, 15};
        static const UINT FLAGS[] = {0x3, 0xF, 0x800, 0x80F, 0x400F, 0x800F};
        int e, f;
        for (e = 0; e < 5; e++) {
            for (f = 0; f < 6; f++) {
                put("kept ");
                one(dc, ground, EDGES[e], FLAGS[f], SIDE - 2, SIDE - 2);
            }
        }
    }
    ExitProcess(42);
}
