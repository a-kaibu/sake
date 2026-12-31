/*
 * 背景の描き方が透明のとき、網かけのブラシで図形の中を塗る各関数が線の間の画素を残すか。12x8 の面に同じ絵を置いてから塗り、返り値と最後のエラーと、塗った後の面を一行ずつ書く。
 * 面の画素は一文字で表す: . 地、# 境の色、o ほかの色、b 塗りのブラシの色、? それ以外。
 */
#include "answer.h"
#include "gdi.h"

IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int width, int height);
IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Polygon(HDC dc, const POINT *points, int count);
IMPORT BOOL WINAPI Pie(HDC dc, int left, int top, int right, int bottom, int x1, int y1, int x2, int y2);
IMPORT BOOL WINAPI FillRgn(HDC dc, HRGN region, HBRUSH brush);
IMPORT BOOL WINAPI PaintRgn(HDC dc, HRGN region);
IMPORT BOOL WINAPI FrameRgn(HDC dc, HRGN region, HBRUSH brush, int width, int height);
IMPORT HRGN WINAPI CreateRectRgn(int left, int top, int right, int bottom);
IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT BOOL WINAPI FillPath(HDC dc);
IMPORT HBRUSH WINAPI CreatePatternBrush(HBITMAP bitmap);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, UINT planes, UINT bits, const void *data);
IMPORT HBITMAP WINAPI CreateCompatibleBitmap(HDC dc, int width, int height);
IMPORT HDC WINAPI GetDC(HANDLE window);
IMPORT BOOL WINAPI SetBrushOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT int WINAPI SetROP2(HDC dc, int mode);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, void *old);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, void *old);
IMPORT HBRUSH WINAPI CreateHatchBrush(int style, COLORREF color);
IMPORT COLORREF WINAPI SetBkColor(HDC dc, COLORREF color);

#define WIDE 12
#define TALL 8
#define GROUND 0x00FFFFFFu
#define EDGE 0x00000000u
#define OTHER 0x000000FFu
#define PAINT 0x0000FF00u

/* 絵: 斜めのすき間のある囲い (左) と、別の色の島のある部屋 (右)。 */
static const char *const PICTURE[TALL] = {
    "............",
    ".####..####.",
    ".#..#..#oo#.",
    ".#..#..#o.#.",
    ".###...#..#.",
    "....#..##.#.",
    ".........#..",
    "............",
};

static BITMAPINFO256 info;
static HDC dc;
static DWORD *pixels;

/* 白黒の装置のビットマップは灰色でない色を置けないので、ほかの色の画素を境の色にする。 */
static int mono;

static COLORREF colour_of(char c) {
    return c == '#' ? EDGE : c == 'o' ? (mono ? EDGE : OTHER) : GROUND;
}

/* SetPixel も描き方 (ROP2) に従うかもしれないので、絵は R2_COPYPEN で置く。 */
static void reset(void) {
    int x, y;
    int mode = SetROP2(dc, 13);
    GdiFlush();
    for (y = 0; y < TALL; y++) {
        for (x = 0; x < WIDE; x++) {
            SetPixel(dc, x, y, colour_of(PICTURE[y][x]));
        }
    }
    GdiFlush();
    SetROP2(dc, mode);
}

static void picture(void) {
    int x, y;
    GdiFlush();
    for (y = 0; y < TALL; y++) {
        char line[WIDE + 2];
        for (x = 0; x < WIDE; x++) {
            COLORREF c = GetPixel(dc, x, y);
            line[x] = c == GROUND ? '.' : c == EDGE ? '#' : c == OTHER ? 'o' : c == PAINT ? 'b' : '?';
        }
        line[WIDE] = ' ';
        line[WIDE + 1] = 0;
        put(line);
    }
    put("\r\n");
}

static void section(WORD bits) {
    LPVOID at;
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = -TALL;
    info.header.planes = 1;
    info.header.bit_count = bits;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, &at, NULL, 0));
    pixels = at;
}

static const POINT CORNERS[4] = { { 1, 1 }, { 11, 1 }, { 11, 7 }, { 1, 7 } };
static const RECT WHOLE = { 0, 0, WIDE, TALL };

static HBRUSH hatch;
static HRGN region;

static void shapes(const char *mode) {
    put(mode);
    put("\r\n");
    reset();
    ANSWER("rectangle", Rectangle(dc, 0, 0, WIDE, TALL));
    picture();
    reset();
    ANSWER("roundrect", RoundRect(dc, 0, 0, WIDE, TALL, 4, 4));
    picture();
    reset();
    ANSWER("ellipse", Ellipse(dc, 0, 0, WIDE, TALL));
    picture();
    reset();
    ANSWER("polygon", Polygon(dc, CORNERS, 4));
    picture();
    reset();
    ANSWER("pie", Pie(dc, 0, 0, WIDE, TALL, WIDE, 0, 0, 0));
    picture();
    reset();
    ANSWER("fillrect", FillRect(dc, &WHOLE, hatch));
    picture();
    reset();
    ANSWER("fillrgn", FillRgn(dc, region, hatch));
    picture();
    reset();
    ANSWER("paintrgn", PaintRgn(dc, region));
    picture();
    reset();
    BeginPath(dc);
    Polygon(dc, CORNERS, 4);
    EndPath(dc);
    ANSWER("fillpath", FillPath(dc));
    picture();
    reset();
    ANSWER("framergn", FrameRgn(dc, region, hatch, 3, 2));
    picture();
}

void entry(void) {
    int kind;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    hatch = CreateHatchBrush(4, PAINT);
    region = CreateRectRgn(1, 1, 11, 7);
    for (kind = 0; kind < 3; kind++) {
        if (kind == 0) {
            section(32);
        } else if (kind == 1) {
            SelectObject(dc, CreateCompatibleBitmap(GetDC(NULL), WIDE, TALL));
        } else {
            section(16);
        }
        SelectObject(dc, hatch);
        SetBkColor(dc, OTHER);
        SetBkMode(dc, 1);
        shapes("transparent");
        SetBkMode(dc, 2);
        shapes("opaque");
        SetBkMode(dc, 1);
        SetROP2(dc, 7);
        shapes("transparent.xor");
        SetBkMode(dc, 2);
        shapes("opaque.xor");
        SetROP2(dc, 13);
    }
    /* 16 ビットの面の R2_NOTCOPYPEN の領域の塗り。偶数と奇数の列で値が変わるかを見る。 */
    section(16);
    SelectObject(dc, CreateSolidBrush(PAINT));
    SetROP2(dc, 4);
    reset();
    ANSWER("fillrgn.notcopy", FillRgn(dc, region, CreateSolidBrush(PAINT)));
    picture();
    reset();
    ANSWER("paintrgn.notcopy", PaintRgn(dc, region));
    picture();
    ExitProcess(42);
}
