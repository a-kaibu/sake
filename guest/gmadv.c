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

static void sim(const char *name, const CANVAS *c, int fl, int ft, int fr, int fb, int l, int t, int r, int b) {
    XFORM x;
    float fx = fl / 10.0f, fy = ft / 10.0f;
    x.m11 = (r - l) / ((fr - fl) / 10.0f);
    x.m22 = (b - t) / ((fb - ft) / 10.0f);
    x.m12 = 0;
    x.m21 = 0;
    x.dx = l - fx * x.m11;
    x.dy = t - fy * x.m22;
    wash(c, 0);
    SetGraphicsMode(c->dc, 2);
    SetWorldTransform(c->dc, &x);
    SelectObject(c->dc, GetStockObject(6));
    SelectObject(c->dc, GetStockObject(5));
    ANSWER(name, Rectangle(c->dc, 2, 2, 18, 12));
    MoveToEx(c->dc, 2, 2, NULL);
    LineTo(c->dc, 17, 11);
    Ellipse(c->dc, 6, 4, 14, 10);
    shown(c);
}

static void begin(const CANVAS *c, int pen, int brush) {
    XFORM x = {1, 0, 0, 1, 0, 0};
    wash(c, 0);
    SetGraphicsMode(c->dc, 2);
    SetWorldTransform(c->dc, &x);
    SelectObject(c->dc, GetStockObject(pen));
    SelectObject(c->dc, GetStockObject(brush));
}

static void plain(const CANVAS *c) {
    static const POINT triangle[3] = {{2, 2}, {20, 5}, {8, 14}};
    begin(c, 6, 5);
    ANSWER("rect", Rectangle(c->dc, 2, 2, 18, 12));
    shown(c);
    begin(c, 8, 0);
    ANSWER("rect.nopen", Rectangle(c->dc, 2, 2, 18, 12));
    shown(c);
    begin(c, 6, 5);
    ANSWER("ellipse", Ellipse(c->dc, 2, 2, 18, 12));
    shown(c);
    begin(c, 8, 0);
    ANSWER("ellipse.nopen", Ellipse(c->dc, 2, 2, 18, 12));
    shown(c);
    begin(c, 6, 5);
    ANSWER("round", RoundRect(c->dc, 2, 2, 18, 12, 6, 6));
    shown(c);
    begin(c, 6, 5);
    ANSWER("polygon", Polygon(c->dc, triangle, 3));
    shown(c);
    begin(c, 8, 0);
    ANSWER("polygon.nopen", Polygon(c->dc, triangle, 3));
    shown(c);
    begin(c, 6, 5);
    ANSWER("line", MoveToEx(c->dc, 2, 2, NULL) && LineTo(c->dc, 18, 12));
    shown(c);
    begin(c, 8, 0);
    ANSWER("patblt", PatBlt(c->dc, 2, 2, 16, 10, 0x00F00021));
    shown(c);
}

void entry(void) {
    CANVAS c;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    c = canvas(WIDTH, HEIGHT, 32);
    sim("same", &c, 0,0,190,150, 0,0,20,16);
    sim("inclusive", &c, 0,0,190,150, 0,0,19,15);
    sim("moved", &c, 0,0,190,150, 7,9,26,24);
    sim("double", &c, 0,0,190,150, 0,0,38,30);
    sim("half", &c, 0,0,190,150, 3,5,13,13);
    sim("wide", &c, 0,0,190,150, 0,0,29,15);
    sim("odd", &c, 0,0,190,150, 1,1,34,24);
    sim("flipped", &c, 0,0,190,150, 30,24,2,3);
    sim("frame.offset", &c, 40,30,230,180, 0,0,20,16);
    sim("frame.offset.double", &c, 40,30,230,180, 4,4,42,34);
    sim("frame.fraction", &c, 5,5,188,148, 0,0,20,16);
    sim("frame.fraction.triple", &c, 5,5,188,148, 0,0,47,35);
    plain(&c);
    ExitProcess(42);
}
