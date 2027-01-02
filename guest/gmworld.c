/*
 * 世界の変換が伸縮と端数の平行移動を持つ GM_ADVANCED の線と図形 (PlayEnhMetaFile が枠を描き先へ写すのと同じ写し方)。
 */
#include "gdi.h"
#include "answer.h"
#include "paint.h"
#include "canvas.h"

IMPORT int WINAPI SetGraphicsMode(HDC dc, int mode);
typedef struct { float m11, m12, m21, m22, dx, dy; } XFORM;
IMPORT BOOL WINAPI SetWorldTransform(HDC dc, const XFORM *x);
IMPORT BOOL WINAPI Ellipse(HDC dc, int l, int t, int r, int b);
IMPORT BOOL WINAPI RoundRect(HDC dc, int l, int t, int r, int b, int w, int h);
IMPORT BOOL WINAPI Polygon(HDC dc, const POINT *points, int count);
IMPORT BOOL WINAPI PatBlt(HDC dc, int x, int y, int w, int h, DWORD rop);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT BOOL WINAPI Arc(HDC dc, int l, int t, int r, int b, int x1, int y1, int x2, int y2);
IMPORT BOOL WINAPI Pie(HDC dc, int l, int t, int r, int b, int x1, int y1, int x2, int y2);
IMPORT BOOL WINAPI Chord(HDC dc, int l, int t, int r, int b, int x1, int y1, int x2, int y2);
IMPORT int WINAPI FrameRect(HDC dc, const RECT *rect, HGDIOBJ brush);
IMPORT BOOL WINAPI InvertRect(HDC dc, const RECT *rect);
IMPORT BOOL WINAPI DrawFocusRect(HDC dc, const RECT *rect);
IMPORT HRGN WINAPI CreateRectRgn(int l, int t, int r, int b);
IMPORT BOOL WINAPI PaintRgn(HDC dc, HRGN rgn);
IMPORT BOOL WINAPI FillRgn(HDC dc, HRGN rgn, HGDIOBJ brush);
IMPORT BOOL WINAPI Rectangle(HDC dc, int l, int t, int r, int b);
IMPORT BOOL WINAPI Polyline(HDC dc, const POINT *points, int count);

IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT HANDLE WINAPI SetEnhMetaFileBits(UINT size, const void *bits);
IMPORT BOOL WINAPI PlayEnhMetaFile(HDC dc, HANDLE file, const RECT *rect);
IMPORT BOOL WINAPI DeleteEnhMetaFile(HANDLE file);
IMPORT BOOL WINAPI SetRect(RECT *rect, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *at);
IMPORT HGDIOBJ WINAPI GetStockObject(int object);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, void *old);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, void *old);

#define WIDTH 48
#define HEIGHT 36

int _fltused;





/* 1 画素が 0.1 mm の装置 (1000 画素が 100 mm) で作った、枠 frame と外接の四角 bounds の見出し。 */


/* 四角、その対角の線、楕円を白で描く。 */

static void shown(const CANVAS *c) {
    char text[WIDTH + 1];
    int x;
    int y;
    GdiFlush();
    text[WIDTH] = 0;
    for (y = 0; y < HEIGHT; y++) {
        for (x = 0; x < WIDTH; x++) {
            DWORD pixel = *(const DWORD *)(c->bits + y * c->pitch + x * 4) & 0xFFFFFF;
            text[x] = pixel == 0 ? '.' : pixel == 0xFFFFFF ? '#' : '?';
        }
        put(text);
        put("\r\n");
    }
}

static void begin(const CANVAS *c, const XFORM *x, int pen, int brush) {
    wash(c, 0);
    SetGraphicsMode(c->dc, 2);
    SetWorldTransform(c->dc, x);
    SelectObject(c->dc, GetStockObject(pen));
    SelectObject(c->dc, GetStockObject(brush));
}

/* 図形の番号 shape を論理の座標で描く。 */
static int draw(HDC dc, int shape) {
    static const POINT OPEN[4] = {{2, 2}, {15, 4}, {4, 13}, {17, 11}};
    static const POINT CLOSED[4] = {{2, 3}, {15, 2}, {17, 12}, {5, 11}};
    switch (shape) {
    case 0: MoveToEx(dc, 2, 2, NULL); return LineTo(dc, 17, 11);
    case 1: return Polyline(dc, OPEN, 4);
    case 2: return Rectangle(dc, 2, 2, 18, 12);
    case 3: return Ellipse(dc, 2, 2, 18, 12);
    case 4: return RoundRect(dc, 2, 2, 18, 12, 6, 6);
    case 5: return Polygon(dc, CLOSED, 4);
    default: return PatBlt(dc, 2, 2, 16, 10, 0x00FF0062);
    }
}

void entry(void) {
    static const char *const NAMES[7] = {"line", "polyline", "rect", "ellipse", "round", "polygon", "patblt"};
    /* m11, m22, dx, dy を 1/190 の単位で持つ。 */
    static const int WORLDS[12][4] = {
        {190, 190, 95, 95},   {285, 285, 0, 0},     {200, 200, 0, 0},     {196, 197, 0, 0},
        {95, 143, 238, 95},   {475, 247, 57, 133},  {380, 380, 0, 0},     {-238, 190, 8550, 0},
        {190, -238, 0, 6650}, {237, 211, 13, 171},  {333, 333, 190, 190}, {141, 119, 0, 0},
    };
    CANVAS c;
    int world;
    int shape;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    c = canvas(WIDTH, HEIGHT, 32);
    for (world = 0; world < 12; world++) {
        XFORM x = {0};
        x.m11 = (float)WORLDS[world][0] / 190.0f;
        x.m22 = (float)WORLDS[world][1] / 190.0f;
        x.dx = (float)WORLDS[world][2] / 190.0f;
        x.dy = (float)WORLDS[world][3] / 190.0f;
        line("world", (DWORD)world);
        for (shape = 0; shape < 7; shape++) {
            begin(&c, &x, 6, 5);
            ANSWER(NAMES[shape], draw(c.dc, shape));
            shown(&c);
            if (shape >= 2 && shape < 6) {
                begin(&c, &x, 8, 0);
                ANSWER("null", draw(c.dc, shape));
                shown(&c);
            }
        }
    }
    ExitProcess(42);
}
