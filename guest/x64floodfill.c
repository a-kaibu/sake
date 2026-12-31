/*
 * x64 の FloodFill と ExtFloodFill。32 ビットの DIB の画素を直接置いて塗り、返り値と最後のエラーと、塗った後の面を一行ずつ書く。
 * 面の画素は一文字で表す: . 地、# 境の色、b 塗りのブラシの色、? それ以外。
 */
#include "answer.h"
#include "gdi.h"

IMPORT BOOL WINAPI ExtFloodFill(HDC dc, int x, int y, COLORREF color, UINT type);
IMPORT BOOL WINAPI FloodFill(HDC dc, int x, int y, COLORREF color);

#define WIDE 8
#define TALL 5
#define GROUND 0x00FFFFFFu
#define EDGE 0x00000000u
#define PAINT 0x0000FF00u

static const char *const PICTURE[TALL] = {
    "........",
    ".#####..",
    ".#...#..",
    ".#####..",
    "........",
};

static BITMAPINFO256 info;
static DWORD *pixels;

static void reset(void) {
    int x, y;
    GdiFlush();
    for (y = 0; y < TALL; y++) {
        for (x = 0; x < WIDE; x++) {
            pixels[y * WIDE + x] = PICTURE[y][x] == '#' ? EDGE : GROUND;
        }
    }
}

static void picture(void) {
    int x, y;
    GdiFlush();
    for (y = 0; y < TALL; y++) {
        char line[WIDE + 2];
        for (x = 0; x < WIDE; x++) {
            DWORD c = pixels[y * WIDE + x] & 0x00FFFFFFu;
            line[x] = c == GROUND ? '.' : c == EDGE ? '#' : c == PAINT ? 'b' : '?';
        }
        line[WIDE] = ' ';
        line[WIDE + 1] = 0;
        put(line);
    }
    put("\r\n");
}

void entry(void) {
    HDC dc;
    LPVOID at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(NULL);
    info.header.size = 40;
    info.header.width = WIDE;
    info.header.height = -TALL;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, &at, NULL, 0));
    pixels = at;
    SelectObject(dc, CreateSolidBrush(PAINT));
    reset();
    ANSWER("border", FloodFill(dc, 0, 0, EDGE));
    picture();
    reset();
    ANSWER("surface", ExtFloodFill(dc, 2, 2, GROUND, 1));
    picture();
    reset();
    ANSWER("on", ExtFloodFill(dc, 1, 1, EDGE, 0));
    picture();
    ExitProcess(42);
}
