/*
 * FloodFill と ExtFloodFill の答え。12x8 の面に同じ絵を置いてから塗り、返り値と最後のエラーと、塗った後の面を一行ずつ書く。
 * 面の画素は一文字で表す: . 地、# 境の色、o ほかの色、b 塗りのブラシの色、? それ以外。
 */
#include "answer.h"
#include "gdi.h"

IMPORT BOOL WINAPI ExtFloodFill(HDC dc, int x, int y, COLORREF color, UINT type);
IMPORT BOOL WINAPI FloodFill(HDC dc, int x, int y, COLORREF color);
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

#define BORDER 0u
#define SURFACE 1u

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

static void reset(void) {
    int x, y;
    GdiFlush();
    for (y = 0; y < TALL; y++) {
        for (x = 0; x < WIDE; x++) {
            SetPixel(dc, x, y, colour_of(PICTURE[y][x]));
        }
    }
    GdiFlush();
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

/* 面の一行の画素の値。 */
static void row(int y) {
    DWORD colors[WIDE];
    int x;
    GdiFlush();
    for (x = 0; x < WIDE; x++) {
        colors[x] = GetPixel(dc, x, y);
    }
    words(" row", colors, WIDE);
}

static void flood(const char *name, int x, int y, COLORREF color, UINT type) {
    reset();
    ANSWER(name, ExtFloodFill(dc, x, y, color, type));
    picture();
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

void entry(void) {
    HBRUSH paint;
    DWORD *cells;
    LPVOID at;
    HBITMAP tile;
    HRGN whole = NULL;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    section(32);
    paint = CreateSolidBrush(PAINT);
    SelectObject(dc, paint);

    /* 色の種類と始めの点。 */
    flood("border.left", 2, 2, EDGE, BORDER);
    flood("border.right", 9, 3, EDGE, BORDER);
    flood("border.outside", 0, 0, EDGE, BORDER);
    flood("border.on", 1, 1, EDGE, BORDER);
    flood("border.other", 8, 2, EDGE, BORDER);
    flood("surface.ground", 0, 0, GROUND, SURFACE);
    flood("surface.island", 8, 2, OTHER, SURFACE);
    flood("surface.edge", 1, 1, EDGE, SURFACE);
    flood("surface.mismatch", 0, 0, OTHER, SURFACE);
    flood("surface.paintcolor", 0, 0, PAINT, SURFACE);
    flood("border.paintcolor", 2, 2, PAINT, BORDER);
    flood("surface.high", 8, 2, OTHER | 0x01000000u, SURFACE);
    flood("surface.index", 8, 2, 0x01000000u | 249u, SURFACE);
    flood("surface.paletterelative", 8, 2, 0x02000000u | OTHER, SURFACE);
    flood("surface.near", 8, 2, OTHER - 1u, SURFACE);

    /* 範囲の外の点と、知らない種類と、違うハンドル。 */
    flood("outside.negative", -1, 0, EDGE, BORDER);
    flood("outside.right", WIDE, 0, EDGE, BORDER);
    flood("outside.surface", 0, TALL, GROUND, SURFACE);
    flood("type.2", 2, 2, EDGE, 2u);
    flood("type.all", 2, 2, EDGE, 0xFFFFFFFFu);
    ANSWER("dc.null", ExtFloodFill(NULL, 2, 2, EDGE, BORDER));
    ANSWER("dc.brush", ExtFloodFill((HDC)paint, 2, 2, EDGE, BORDER));
    reset();
    ANSWER("plain", FloodFill(dc, 2, 2, EDGE));
    picture();

    /* ブラシの種類。 */
    SelectObject(dc, GetStockObject(NULL_BRUSH));
    flood("brush.null", 2, 2, EDGE, BORDER);
    flood("brush.null.on", 1, 1, EDGE, BORDER);
    tile = CreateDIBSection(NULL, (info.header.width = 8, info.header.height = -8, &info), 0, &at, NULL, 0);
    cells = at;
    for (i = 0; i < 64; i++) {
        cells[i] = (i % 8 < 3 && i / 8 < 2) ? 0x0000FF00u : (i % 8 == 5) ? 0x00000000u : 0x00FFFFFFu;
    }
    info.header.width = WIDE;
    info.header.height = -TALL;
    SelectObject(dc, CreatePatternBrush(tile));
    flood("brush.pattern", 0, 0, EDGE, BORDER);
    flood("brush.pattern.surface", 0, 0, GROUND, SURFACE);
    SetBrushOrgEx(dc, 1, 3, NULL);
    flood("brush.pattern.origin", 0, 0, GROUND, SURFACE);
    SetBrushOrgEx(dc, 0, 0, NULL);
    SelectObject(dc, CreateHatchBrush(4, PAINT));
    flood("brush.hatch", 0, 0, GROUND, SURFACE);
    SetBkColor(dc, OTHER);
    SetBkMode(dc, 1);
    flood("brush.hatch.transparent", 0, 0, GROUND, SURFACE);
    SetBkMode(dc, 2);
    flood("brush.hatch.opaque", 0, 0, GROUND, SURFACE);
    SetBkColor(dc, GROUND);
    SelectObject(dc, paint);

    /* 描き方 (ROP2) と clip と座標の写し。絵は描き方を戻してから置く。 */
    for (i = 1; i <= 16; i++) {
        SetROP2(dc, 13);
        reset();
        SetROP2(dc, i);
        ANSWER("rop2", ExtFloodFill(dc, 2, 2, EDGE, BORDER));
        SetROP2(dc, 13);
        row(3);
    }
    reset();
    IntersectClipRect(dc, 0, 0, 6, 5);
    ANSWER("clip.inside", ExtFloodFill(dc, 0, 0, GROUND, SURFACE));
    SelectClipRgn(dc, whole);
    picture();
    reset();
    IntersectClipRect(dc, 0, 0, 6, 5);
    ANSWER("clip.outside", ExtFloodFill(dc, 7, 7, GROUND, SURFACE));
    ANSWER("clip.outside.border", ExtFloodFill(dc, 7, 7, EDGE, BORDER));
    ANSWER("clip.border", ExtFloodFill(dc, 0, 0, EDGE, BORDER));
    SelectClipRgn(dc, whole);
    picture();
    reset();
    IntersectClipRect(dc, 3, 3, 3, 3);
    ANSWER("clip.empty", ExtFloodFill(dc, 0, 0, EDGE, BORDER));
    SelectClipRgn(dc, whole);
    picture();
    reset();
    SetViewportOrgEx(dc, 1, 1, NULL);
    ANSWER("moved", ExtFloodFill(dc, 1, 1, EDGE, BORDER));
    SetViewportOrgEx(dc, 0, 0, NULL);
    picture();
    reset();
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, 1, 1, NULL);
    SetViewportExtEx(dc, 2, 2, NULL);
    ANSWER("scaled", ExtFloodFill(dc, 1, 1, EDGE, BORDER));
    SetMapMode(dc, 1);
    picture();

    /* 塗らないブラシと、知らない種類の始めの点。 */
    SelectObject(dc, GetStockObject(NULL_BRUSH));
    flood("null.outside", -1, 0, EDGE, BORDER);
    flood("null.mismatch", 0, 0, OTHER, SURFACE);
    flood("null.type", 2, 2, EDGE, 2u);
    ANSWER("null.dc", ExtFloodFill(NULL, 2, 2, EDGE, BORDER));
    SelectObject(dc, paint);
    flood("type.far", 0, 0, EDGE, 2u);
    flood("type.island", 8, 2, EDGE, 2u);
    flood("type.outside", -1, 0, EDGE, 2u);
    SelectObject(dc, CreateSolidBrush(GROUND));
    flood("same.surface", 0, 0, GROUND, SURFACE);
    flood("same.border", 0, 0, EDGE, BORDER);
    SelectObject(dc, paint);

    /* ほかの深さの面。 */
    section(24);
    flood("depth.24", 8, 2, OTHER, SURFACE);
    section(16);
    flood("depth.16", 8, 2, OTHER, SURFACE);
    flood("depth.16.near", 8, 2, OTHER - 3u, SURFACE);
    flood("depth.16.border", 2, 2, 0x00030303u, BORDER);
    info.header.clr_used = 4;
    *(DWORD *)&info.colors[0] = 0x00FFFFFFu;
    *(DWORD *)&info.colors[1] = 0x00000000u;
    *(DWORD *)&info.colors[2] = 0x00FF0000u;
    *(DWORD *)&info.colors[3] = 0x0000FF00u;
    section(8);
    flood("depth.8", 8, 2, OTHER, SURFACE);
    flood("depth.8.near", 8, 2, 0x000000F0u, SURFACE);
    flood("depth.8.index", 8, 2, 0x01000000u | 2u, SURFACE);
    flood("depth.8.dibindex", 8, 2, 0x10FF0000u | 2u, SURFACE);
    section(4);
    flood("depth.4", 8, 2, OTHER, SURFACE);
    info.header.clr_used = 0;
    *(DWORD *)&info.colors[0] = 0x00000000u;
    *(DWORD *)&info.colors[1] = 0x00FFFFFFu;
    section(1);
    flood("depth.1", 2, 2, EDGE, BORDER);
    flood("depth.1.grey", 0, 0, 0x00C0C0C0u, SURFACE);

    /* 装置のビットマップ。 */
    SelectObject(dc, CreateBitmap(WIDE, TALL, 1, 1, NULL));
    mono = 1;
    flood("device.mono", 2, 2, EDGE, BORDER);
    flood("device.mono.red", 0, 0, OTHER, SURFACE);
    mono = 0;
    SelectObject(dc, CreateCompatibleBitmap(GetDC(NULL), WIDE, TALL));
    flood("device.screen", 2, 2, EDGE, BORDER);
    flood("device.screen.surface", 8, 2, OTHER, SURFACE);
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, paint);
    ANSWER("default.bitmap", ExtFloodFill(dc, 0, 0, EDGE, BORDER));
    ANSWER("default.pixel", GetPixel(dc, 0, 0));
    ANSWER("default.outside", ExtFloodFill(dc, 1, 0, EDGE, BORDER));
    ANSWER("default.far", ExtFloodFill(dc, -100, 100, GROUND, SURFACE));
    ANSWER("default.surface", ExtFloodFill(dc, 0, 0, GROUND, SURFACE));
    ANSWER("default.black", ExtFloodFill(dc, 0, 0, EDGE, SURFACE));
    ANSWER("default.pixel", GetPixel(dc, 0, 0));
    ExitProcess(42);
}
