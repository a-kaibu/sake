/*
 * 平行移動に端数のある GM_ADVANCED の化粧線: LineTo とパスの StrokePath。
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
IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT BOOL WINAPI StrokePath(HDC dc);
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

void entry(void) {
    static const int LINES[10][4] = {{2, 2, 17, 11}, {17, 11, 2, 2}, {2, 11, 17, 2}, {17, 2, 2, 11}, {2, 2, 11, 17},
                                     {11, 17, 2, 2}, {2, 2, 12, 12}, {2, 12, 12, 2}, {2, 5, 20, 5}, {5, 2, 5, 20}};
    static const float OFFSETS[8][2] = {{0.5f, 0.5f},   {0.5f, 0.0f},  {0.0f, 0.5f},   {0.25f, 0.25f},
                                       {0.75f, 0.75f}, {0.3125f, 0.6875f}, {-0.5f, -0.5f}, {-0.25f, -0.75f}};
    CANVAS c;
    int half;
    int n;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    c = canvas(WIDTH, HEIGHT, 32);
    for (half = 0; half < 8; half++) {
        XFORM x = {1, 0, 0, 1, 0, 0};
        x.dx = OFFSETS[half][0];
        x.dy = OFFSETS[half][1];
        line("world", (DWORD)half);
        for (n = 0; n < 10; n++) {
            const int *at = LINES[n];
            begin(&c, &x, 6, 5);
            MoveToEx(c.dc, at[0], at[1], NULL);
            ANSWER("line", LineTo(c.dc, at[2], at[3]));
            shown(&c);
            begin(&c, &x, 6, 5);
            BeginPath(c.dc);
            MoveToEx(c.dc, at[0], at[1], NULL);
            LineTo(c.dc, at[2], at[3]);
            EndPath(c.dc);
            ANSWER("path", StrokePath(c.dc));
            shown(&c);
        }
    }
    ExitProcess(42);
}
