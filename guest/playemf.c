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
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, void *old);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, void *old);

#define WIDTH 48
#define HEIGHT 36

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
    file[14] = 1;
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

/* 四角、その対角の線、楕円を白で描く。 */
static void shapes(void) {
    stock(7);
    stock(5);
    record4(43, 2, 2, 18, 12);
    record2(27, 2, 2);
    record2(54, 17, 11);
    record4(42, 6, 4, 14, 10);
}

static HANDLE picture(int left, int top, int right, int bottom, const RECT *bounds) {
    RECT frame;
    SetRect(&frame, left, top, right, bottom);
    header(bounds, &frame);
    shapes();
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

void entry(void) {
    CANVAS c;
    HANDLE usual;
    HANDLE offset;
    HANDLE other;
    HANDLE odd;
    RECT bounds;
    RECT rect;
    POINT at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    c = canvas(WIDTH, HEIGHT, 32);
    SetRect(&bounds, 2, 2, 17, 11);
    usual = picture(0, 0, 190, 150, &bounds);
    line("made", usual != NULL);
    play("same", &c, usual, 0, 0, 20, 16);
    play("inclusive", &c, usual, 0, 0, 19, 15);
    play("moved", &c, usual, 7, 9, 26, 24);
    play("double", &c, usual, 0, 0, 38, 30);
    play("half", &c, usual, 3, 5, 13, 13);
    play("wide", &c, usual, 0, 0, 29, 15);
    play("odd", &c, usual, 1, 1, 34, 24);
    play("flipped", &c, usual, 30, 24, 2, 3);
    play("flat", &c, usual, 5, 5, 5, 20);
    offset = picture(40, 30, 230, 180, &bounds);
    play("frame.offset", &c, offset, 0, 0, 20, 16);
    play("frame.offset.double", &c, offset, 4, 4, 42, 34);
    odd = picture(5, 5, 188, 148, &bounds);
    play("frame.fraction", &c, odd, 0, 0, 20, 16);
    play("frame.fraction.triple", &c, odd, 0, 0, 47, 35);
    SetRect(&bounds, 0, 0, 100, 100);
    other = picture(0, 0, 190, 150, &bounds);
    play("bounds.other", &c, other, 0, 0, 38, 30);
    SetMapMode(c.dc, 8);
    SetWindowExtEx(c.dc, 100, 100, NULL);
    SetViewportExtEx(c.dc, 200, 200, NULL);
    SetViewportOrgEx(c.dc, 3, 2, NULL);
    play("mapped.dc", &c, usual, 0, 0, 19, 15);
    SetMapMode(c.dc, 1);
    SetViewportOrgEx(c.dc, 0, 0, NULL);
    MoveToEx(c.dc, 7, 8, NULL);
    play("position", &c, usual, 0, 0, 20, 16);
    GetCurrentPositionEx(c.dc, &at);
    line("position.x", (DWORD)at.x);
    line("position.y", (DWORD)at.y);
    line("pen.kept", GetCurrentObject(c.dc, 1) == GetStockObject(7));
    line("brush.kept", GetCurrentObject(c.dc, 2) == GetStockObject(0));
    ANSWER("rect.null", PlayEnhMetaFile(c.dc, usual, NULL));
    SetRect(&rect, 0, 0, 20, 16);
    ANSWER("file.null", PlayEnhMetaFile(c.dc, NULL, &rect));
    ANSWER("file.brush", PlayEnhMetaFile(c.dc, GetStockObject(0), &rect));
    ANSWER("dc.null", PlayEnhMetaFile(NULL, usual, &rect));
    ANSWER("dc.brush", PlayEnhMetaFile((HDC)GetStockObject(0), usual, &rect));
    ANSWER("delete", DeleteEnhMetaFile(usual));
    ANSWER("deleted", PlayEnhMetaFile(c.dc, usual, &rect));
    ExitProcess(42);
}
