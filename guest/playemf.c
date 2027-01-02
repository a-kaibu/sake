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

IMPORT HANDLE WINAPI SetEnhMetaFileBits(UINT size, const void *bits);
IMPORT BOOL WINAPI PlayEnhMetaFile(HDC dc, HANDLE file, const RECT *rect);
IMPORT BOOL WINAPI DeleteEnhMetaFile(HANDLE file);
IMPORT BOOL WINAPI SetRect(RECT *rect, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI GetCurrentPositionEx(HDC dc, POINT *at);
IMPORT HGDIOBJ WINAPI GetStockObject(int object);
IMPORT HGDIOBJ WINAPI GetCurrentObject(HDC dc, UINT type);
IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT int WINAPI SetGraphicsMode(HDC dc, int mode);
typedef struct { float m11, m12, m21, m22, dx, dy; } XFORM;
IMPORT BOOL WINAPI SetWorldTransform(HDC dc, const XFORM *x);
IMPORT BOOL WINAPI GetWorldTransform(HDC dc, XFORM *x);
IMPORT int WINAPI GetGraphicsMode(HDC dc);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, COLORREF color);
IMPORT int WINAPI SetPolyFillMode(HDC dc, int mode);
IMPORT int WINAPI GetPolyFillMode(HDC dc);
IMPORT int WINAPI SetROP2(HDC dc, int mode);
IMPORT int WINAPI GetROP2(HDC dc);
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, void *old);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, void *old);

#define WIDTH 48
#define HEIGHT 36

int _fltused;

static DWORD file[256];
static DWORD used;
static DWORD records;

static void word(DWORD value) {
    file[used++] = value;
}

static void record2(DWORD type, int a, int b) {
    word(type);
    word(16);
    word((DWORD)a);
    word((DWORD)b);
    records++;
}

static void record4(DWORD type, int a, int b, int c, int d) {
    word(type);
    word(24);
    word((DWORD)a);
    word((DWORD)b);
    word((DWORD)c);
    word((DWORD)d);
    records++;
}

static void stock(DWORD index) {
    word(37);
    word(12);
    word(0x80000000u | index);
    records++;
}

/* 1 画素が 0.1 mm の装置 (1000 画素が 100 mm) で作った、枠 frame と外接の四角 bounds の見出し。 */
static void header(const RECT *bounds, const RECT *frame) {
    DWORD i;
    for (i = 0; i < 27; i++) {
        file[i] = 0;
    }
    file[0] = 1;
    file[1] = 108;
    file[2] = (DWORD)bounds->left;
    file[3] = (DWORD)bounds->top;
    file[4] = (DWORD)bounds->right;
    file[5] = (DWORD)bounds->bottom;
    file[6] = (DWORD)frame->left;
    file[7] = (DWORD)frame->top;
    file[8] = (DWORD)frame->right;
    file[9] = (DWORD)frame->bottom;
    file[10] = 0x464D4520;
    file[11] = 0x10000;
    file[14] = 8;
    file[18] = 1000;
    file[19] = 1000;
    file[20] = 100;
    file[21] = 100;
    file[25] = 100000;
    file[26] = 100000;
    used = 27;
    records = 1;
}

static HANDLE finished(void) {
    word(14);
    word(20);
    word(0);
    word(16);
    word(20);
    records++;
    file[12] = used * 4;
    file[13] = records;
    return SetEnhMetaFileBits(used * 4, file);
}

static void record1(DWORD type, DWORD a) {
    word(type);
    word(12);
    word(a);
    records++;
}

static void pen_record(DWORD index, DWORD style, int width, DWORD color) {
    word(38);
    word(28);
    word(index);
    word(style);
    word((DWORD)width);
    word(0);
    word(color);
    records++;
}

static void brush_record(DWORD index, DWORD style, DWORD color) {
    word(39);
    word(24);
    word(index);
    word(style);
    word(color);
    word(0);
    records++;
}

static void poly16(DWORD type, const short *points, int count) {
    int i;
    word(type);
    word(28 + 4 * (DWORD)count);
    word(0);
    word(0);
    word((DWORD)-1);
    word((DWORD)-1);
    word((DWORD)count);
    for (i = 0; i < count; i++) {
        word((DWORD)(unsigned short)points[i * 2] | ((DWORD)(unsigned short)points[i * 2 + 1] << 16));
    }
    records++;
}

static void bare(void) {
    record4(43, 2, 2, 12, 9);
    record2(27, 3, 11);
    record2(54, 17, 3);
}

static void made(void) {
    static const short OPEN[6] = {2, 3, 16, 5, 6, 12};
    static const short CLOSED[6] = {3, 2, 15, 8, 5, 11};
    pen_record(1, 0, 0, 0xFFFFFF);
    record1(37, 1);
    brush_record(2, 0, 0x808080);
    record1(37, 2);
    poly16(86, CLOSED, 3);
    record1(37, 0x80000005u);
    poly16(87, OPEN, 3);
    record1(40, 1);
    record1(40, 2);
    record4(43, 10, 6, 18, 12);
}

static void kept(void) {
    stock(6);
    stock(5);
    word(33);
    word(8);
    records++;
    stock(8);
    stock(0);
    record4(43, 2, 2, 8, 8);
    word(34);
    word(12);
    word((DWORD)-1);
    records++;
    record4(43, 10, 2, 16, 8);
    record1(20, 7);
    record4(43, 2, 9, 16, 12);
}

static void star(void) {
    static const short POINTS[10] = {10, 1, 15, 14, 3, 5, 17, 5, 5, 14};
    stock(7);
    stock(0);
    poly16(86, POINTS, 5);
}

static void winding(void) {
    record1(19, 2);
    star();
}

static void over(void) {
    stock(6);
    stock(5);
    word(34);
    word(12);
    word((DWORD)-1);
    records++;
    record4(43, 2, 2, 12, 9);
}

static void selected(void) {
    pen_record(1, 0, 0, 0xFFFFFF);
    record1(37, 1);
    record1(40, 1);
    record4(43, 2, 2, 12, 9);
}

static HANDLE of(void (*body)(void)) {
    RECT bounds;
    RECT frame;
    SetRect(&bounds, 2, 2, 17, 11);
    SetRect(&frame, 0, 0, 190, 150);
    header(&bounds, &frame);
    body();
    return finished();
}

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

static void play(const char *name, const CANVAS *c, HANDLE metafile, int left, int top, int right, int bottom) {
    RECT rect;
    SetRect(&rect, left, top, right, bottom);
    wash(c, 0);
    ANSWER(name, PlayEnhMetaFile(c->dc, metafile, &rect));
    shown(c);
}

static void state(HDC dc) {
    XFORM x = {0};
    GetWorldTransform(dc, &x);
    line("mode", (DWORD)GetGraphicsMode(dc));
    line("m11.bits", *(DWORD *)&x.m11);
    line("dx.bits", *(DWORD *)&x.dx);
    line("rop", (DWORD)GetROP2(dc));
    line("fill", (DWORD)GetPolyFillMode(dc));
}

void entry(void) {
    CANVAS c;
    HANDLE plain;
    HANDLE built;
    HANDLE held;
    HGDIOBJ white;
    XFORM x = {1, 0, 0, 1, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    c = canvas(WIDTH, HEIGHT, 32);
    white = CreatePen(0, 0, 0xFFFFFF);
    plain = of(bare);
    built = of(made);
    held = of(kept);
    SelectObject(c.dc, white);
    SelectObject(c.dc, GetStockObject(5));
    play("bare.hollow", &c, plain, 0, 0, 20, 16);
    play("bare.hollow.double", &c, plain, 0, 0, 38, 30);
    SelectObject(c.dc, GetStockObject(0));
    SelectObject(c.dc, GetStockObject(8));
    play("bare.brush", &c, plain, 0, 0, 20, 16);
    SelectObject(c.dc, white);
    SetROP2(c.dc, 7);
    play("bare.xor", &c, plain, 0, 0, 20, 16);
    SetROP2(c.dc, 13);
    play("made", &c, built, 0, 0, 20, 16);
    play("made.scaled", &c, built, 3, 2, 37, 31);
    line("pen.kept", GetCurrentObject(c.dc, 1) == white);
    play("kept", &c, held, 0, 0, 20, 16);
    play("kept.scaled", &c, held, 3, 2, 37, 31);
    state(c.dc);
    SetPolyFillMode(c.dc, 2);
    play("star.caller.winding", &c, of(star), 0, 0, 20, 16);
    SetPolyFillMode(c.dc, 1);
    play("star.file.winding", &c, of(winding), 0, 0, 20, 16);
    play("star.scaled", &c, of(star), 3, 2, 41, 32);
    play("restore.over", &c, of(over), 0, 0, 20, 16);
    play("delete.selected", &c, of(selected), 0, 0, 20, 16);
    state(c.dc);
    SelectObject(c.dc, white);
    SetGraphicsMode(c.dc, 2);
    x.dx = 5;
    x.dy = 3;
    SetWorldTransform(c.dc, &x);
    play("advanced.moved", &c, plain, 0, 0, 20, 16);
    x.m11 = 2;
    x.m22 = 2;
    SetWorldTransform(c.dc, &x);
    play("advanced.scaled", &c, plain, 0, 0, 20, 16);
    state(c.dc);
    ExitProcess(42);
}
