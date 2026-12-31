/*
 * 写像を変えた DC に CreatePen のペンで引いた線と、同じ装置の点を写像なしで太さ (論理の太さ x 倍率を丸めたもの) で
 * 引いた線を比べる。違えば写像の下の画素を書く (. 地、# 塗り)。引数は固定の場面。
 */
#include "answer.h"
#include "gdi.h"

typedef struct {
    LONG cx;
    LONG cy;
} SIZE;

IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, SIZE *old);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, SIZE *old);
IMPORT BOOL WINAPI SetViewportOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI Polyline(HDC dc, const POINT *points, int count);
IMPORT BOOL WINAPI PatBlt(HDC dc, int x, int y, int width, int height, DWORD rop);
IMPORT BOOL WINAPI GdiFlush(void);

#define SIDE 40
#define WHITE 0x00FFFFFFu

static BITMAPINFOHEADER header;
static HDC dc;
static DWORD *pixels;
static DWORD under[SIDE * SIDE];

/* 写像の倍率。論理の 1 が装置の num / den。 */
typedef struct {
    int xnum;
    int xden;
    int ynum;
    int yden;
} SCALE;

/* 論理の点は倍率の分母の倍数にして、装置の点が整数になるようにする。 */
static const POINT shape[5] = {{1, 1}, {5, 1}, {4, 4}, {1, 3}, {1, 1}};

static void clear(void) {
    int i;
    GdiFlush();
    for (i = 0; i < SIDE * SIDE; i++) {
        pixels[i] = WHITE;
    }
}

static void image(const DWORD *from) {
    int x, y;
    for (y = 0; y < SIDE; y++) {
        char row[SIDE + 1];
        for (x = 0; x < SIDE; x++) {
            row[x] = (from[y * SIDE + x] & WHITE) == WHITE ? '.' : '#';
        }
        row[SIDE] = 0;
        put(row);
        put("\r\n");
    }
}

static void scene(int number, SCALE scale, int width, int matched) {
    POINT logical[5], device[5];
    HGDIOBJ pen, old;
    DWORD differ = 0;
    int i;
    for (i = 0; i < 5; i++) {
        logical[i].x = shape[i].x * scale.xden;
        logical[i].y = shape[i].y * scale.yden;
        device[i].x = shape[i].x * scale.xnum + 4;
        device[i].y = shape[i].y * scale.ynum + 4;
    }
    clear();
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, scale.xden, scale.yden, NULL);
    SetViewportExtEx(dc, scale.xnum, scale.ynum, NULL);
    SetViewportOrgEx(dc, 4, 4, NULL);
    pen = CreatePen(0, width, 0);
    old = SelectObject(dc, pen);
    Polyline(dc, logical, 5);
    GdiFlush();
    for (i = 0; i < SIDE * SIDE; i++) {
        under[i] = pixels[i];
    }
    SetMapMode(dc, 1);
    SetViewportOrgEx(dc, 0, 0, NULL);
    SelectObject(dc, old);
    DeleteObject(pen);
    clear();
    pen = CreatePen(0, matched, 0);
    old = SelectObject(dc, pen);
    Polyline(dc, device, 5);
    GdiFlush();
    for (i = 0; i < SIDE * SIDE; i++) {
        differ += (under[i] & WHITE) != (pixels[i] & WHITE);
    }
    SelectObject(dc, old);
    DeleteObject(pen);
    line("scene", (DWORD)number);
    line(" differ", differ);
    if (differ != 0) {
        image(under);
    }
}

void entry(void) {
    static const SCALE scales[] = {
        {2, 1, 2, 1}, {3, 1, 3, 1}, {5, 1, 5, 1}, {3, 2, 3, 2}, {1, 2, 1, 2}, {3, 1, 1, 1},
        {1, 1, 3, 1}, {3, 1, 2, 1},
    };
    /* 太さと、比べる装置の太さ。 */
    static const int widths[] = {1, 2, 3, 5};
    static const int magnitude[8][4] = {
        {2, 4, 6, 10}, {3, 6, 9, 15}, {5, 10, 15, 25}, {2, 3, 5, 8}, {1, 1, 2, 3}, {3, 6, 9, 15},
        {1, 2, 3, 5}, {3, 6, 9, 15},
    };
    LPVOID at;
    int s, w;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    header.size = sizeof(BITMAPINFOHEADER);
    header.width = SIDE;
    header.height = -SIDE;
    header.planes = 1;
    header.bit_count = 32;
    dc = CreateCompatibleDC(NULL);
    SelectObject(dc, CreateDIBSection(dc, &header, 0, &at, NULL, 0));
    pixels = at;
    for (s = 0; s < 8; s++) {
        SCALE scale = scales[s];
        for (w = 0; w < 4; w++) {
            scene(s * 4 + w, scale, widths[w], magnitude[s][w]);
        }
    }
    ExitProcess(42);
}
