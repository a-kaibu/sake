/*
 * 拡張メタファイルの再生 (gdi32 の PlayEnhMetaFile)。
 *
 * - 枠 (rclFrame) から描き先の四角への写し方: 等倍、拡大、縮小、軸の反転、縦横で違う倍率、枠の原点のずれ。
 * - 見出しの外接の四角 (rclBounds) と装置の大きさの関わり、DC に前から置いた写像。
 * - 答えと最後のエラー、再生の後の位置とペン、NULL の四角、EMF でないハンドル。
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

static void begin(const CANVAS *c, int pen, int brush) {
    XFORM x = {1, 0, 0, 1, 0, 0};
    wash(c, 0);
    SetGraphicsMode(c->dc, 2);
    SetWorldTransform(c->dc, &x);
    SelectObject(c->dc, GetStockObject(pen));
    SelectObject(c->dc, GetStockObject(brush));
}

static HGDIOBJ wide;
static HGDIOBJ inside;

/* 図形の番号 shape を、箱 (l, t, r, b) で描く。 */
static int draw(HDC dc, int shape, int l, int t, int r, int b) {
    RECT rect;
    SetRect(&rect, l, t, r, b);
    switch (shape) {
    case 0: return Rectangle(dc, l, t, r, b);
    case 1: return RoundRect(dc, l, t, r, b, 6, 6);
    case 2: return Ellipse(dc, l, t, r, b);
    case 3: return Pie(dc, l, t, r, b, 40, 0, 0, 0);
    case 4: return Chord(dc, l, t, r, b, 40, 0, 0, 0);
    case 5: return Arc(dc, l, t, r, b, 40, 0, 0, 0);
    case 6: return FillRect(dc, &rect, (HBRUSH)GetStockObject(0));
    case 7: return FrameRect(dc, &rect, GetStockObject(0));
    case 8: return InvertRect(dc, &rect);
    case 9: return PaintRgn(dc, CreateRectRgn(l, t, r, b));
    default: return DrawFocusRect(dc, &rect);
    }
}

/* pen: 0 は白の細いペン、1 は NULL、2 は太さ 3、3 は太さ 4 の PS_INSIDEFRAME。 */
static void one(const CANVAS *c, const char *name, int shape, int pen, int l, int t, int r, int b) {
    static const int STOCKS[2] = {6, 8};
    begin(c, pen == 1 ? STOCKS[1] : STOCKS[0], pen == 1 ? 0 : 5);
    if (pen == 2) {
        SelectObject(c->dc, wide);
    }
    if (pen == 3) {
        SelectObject(c->dc, inside);
    }
    ANSWER(name, draw(c->dc, shape, l, t, r, b));
    shown(c);
}

void entry(void) {
    static const char *const NAMES[11] = {"rect", "round", "ellipse", "pie", "chord", "arc", "fill", "frame", "invert", "region", "focus"};
    static const int BOXES[7][4] = {{2, 2, 18, 12}, {3, 2, 16, 15}, {2, 2, 9, 7}, {20, 14, 4, 3}, {5, 2, 5, 9}, {2, 5, 9, 5}, {4, 4, 4, 4}};
    CANVAS c;
    int shape;
    int box;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    c = canvas(WIDTH, HEIGHT, 32);
    wide = CreatePen(0, 3, 0xFFFFFF);
    inside = CreatePen(6, 4, 0xFFFFFF);
    for (box = 0; box < 7; box++) {
        for (shape = 0; shape < (box < 3 ? 11 : 10); shape++) {
            const int *at = BOXES[box];
            line("box", (DWORD)box);
            one(&c, NAMES[shape], shape, 0, at[0], at[1], at[2], at[3]);
            if (shape < 6) {
                one(&c, "null", shape, 1, at[0], at[1], at[2], at[3]);
            }
            if (shape < 6 && box < 2) {
                one(&c, "wide", shape, 2, at[0], at[1], at[2], at[3]);
                one(&c, "inside", shape, 3, at[0], at[1], at[2], at[3]);
            }
        }
    }
    for (box = 1; box <= 2; box++) {
        HRGN area = CreateRectRgn(2, 2, 18, 12);
        begin(&c, 6, 5);
        SetGraphicsMode(c.dc, box);
        line("mode", (DWORD)box);
        ANSWER("paint.hollow", PaintRgn(c.dc, area));
        ANSWER("fillrgn.hollow", FillRgn(c.dc, area, GetStockObject(5)));
        ANSWER("fillrgn.white", FillRgn(c.dc, area, GetStockObject(0)));
        SelectObject(c.dc, GetStockObject(0));
        ANSWER("paint.white", PaintRgn(c.dc, area));
        shown(&c);
    }
    for (box = 4; box < 10; box++) {
        static const int THIN[6][4] = {{4, 4, 4, 4}, {4, 4, 4, 8}, {4, 4, 8, 4}, {4, 4, 5, 5}, {4, 4, 5, 8}, {4, 4, 6, 6}};
        const int *at = THIN[box - 4];
        RECT rect;
        SetRect(&rect, at[0], at[1], at[2], at[3]);
        begin(&c, 6, 5);
        SetGraphicsMode(c.dc, 1);
        line("thin", (DWORD)box);
        ANSWER("frame.thin", FrameRect(c.dc, &rect, GetStockObject(0)));
        shown(&c);
    }
    ExitProcess(42);
}
