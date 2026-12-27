/*
 * x64 のアプリがペンとブラシを作り、メモリの DC に選んで描く縦断シナリオ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。描いた結果は画素の要約で書き、出力には、
 * 実行のたびに変わる値 (ハンドル) を含めない。
 */
#include "out.h"

typedef void *HDC, *HGDIOBJ, *HPEN, *HBRUSH, *HBITMAP;
typedef __SIZE_TYPE__ ULONG_PTR;
typedef struct {
    LONG x, y;
} POINT;
typedef struct {
    DWORD style;
    POINT width;
    DWORD color;
} LOGPEN;
typedef struct {
    DWORD style;
    DWORD color;
    ULONG_PTR hatch;
} LOGBRUSH;

IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT HBITMAP WINAPI CreateBitmap(int width, int height, unsigned planes, unsigned bits, const void *data);
IMPORT HGDIOBJ WINAPI SelectObject(HDC dc, HGDIOBJ object);
IMPORT BOOL WINAPI DeleteObject(HGDIOBJ object);
IMPORT HGDIOBJ WINAPI GetStockObject(int which);
IMPORT DWORD WINAPI GetObjectType(HGDIOBJ object);
IMPORT BOOL WINAPI UnrealizeObject(HGDIOBJ object);
IMPORT BOOL WINAPI PatBlt(HDC dc, int x, int y, int width, int height, DWORD rop);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Polygon(HDC dc, const POINT *points, int count);
#ifndef _WIN64
IMPORT BOOL WINAPI SetMiterLimit(HDC dc, float limit, float *old);
#endif
IMPORT DWORD WINAPI GetPixel(HDC dc, int x, int y);
IMPORT HPEN WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HPEN WINAPI CreatePenIndirect(const LOGPEN *pen);
IMPORT HPEN WINAPI ExtCreatePen(DWORD style, DWORD width, const LOGBRUSH *brush, DWORD count, const DWORD *lengths);
IMPORT HBRUSH WINAPI CreateSolidBrush(DWORD color);
IMPORT HBRUSH WINAPI CreateHatchBrush(int style, DWORD color);
IMPORT HBRUSH WINAPI CreateBrushIndirect(const LOGBRUSH *brush);

/* 浮動小数点の定数を渡すと、リンクに要る印。 */
int _fltused;

#define SIDE 24
#define PATCOPY 0x00F00021u

static HDC dc;

/* 画素の行を、白は '.'、他は '#' で書く。 */
static void rows(void) {
    char text[SIDE + 1];
    int x, y;
    for (y = 0; y < SIDE; y++) {
        for (x = 0; x < SIDE; x++) {
            text[x] = GetPixel(dc, x, y) == 0x00ffffff ? '.' : '#';
        }
        text[SIDE] = 0;
        put(text);
        put("\r\n");
    }
}

/* 作れたかと最後のエラー。作れた道具は選んで四角形を描き、画素の要約を書いて消す。 */
static void drawn(const char *name, HGDIOBJ tool) {
    DWORD error = GetLastError();
    DWORD sum = 2166136261u;
    HGDIOBJ old;
    int x, y;
    line(name, tool != 0);
    line("  error", error);
    if (tool) {
        SelectObject(dc, GetStockObject(0));
        PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
        old = SelectObject(dc, tool);
        Rectangle(dc, 3, 3, 21, 21);
        for (y = 0; y < SIDE; y++) {
            for (x = 0; x < SIDE; x++) {
                sum = (sum ^ GetPixel(dc, x, y)) * 16777619u;
            }
        }
        line("  pixels", sum);
        rows();
        SelectObject(dc, old);
        DeleteObject(tool);
    }
    SetLastError(0);
}

static void pens(void) {
    static const LOGPEN wide = {0, {5, 99}, 0x000000ff};
    static const LOGPEN none = {5, {1, 0}, 0x00ff0000};
    static const LOGBRUSH solid = {0, 0x0000ff00, 0};
    static const DWORD runs[2] = {4, 2};
    drawn("CreatePen", CreatePen(0, 3, 0x000000ff));
    drawn("CreatePen.dash", CreatePen(1, 1, 0x00ff0000));
    drawn("CreatePen.negative", CreatePen(0, -3, 0x00ff0000));
    drawn("CreatePenIndirect", CreatePenIndirect(&wide));
    drawn("CreatePenIndirect.null", CreatePenIndirect(&none));
    drawn("ExtCreatePen", ExtCreatePen(0, 1, &solid, 0, 0));
    drawn("ExtCreatePen.geometric", ExtCreatePen(0x00010000, 4, &solid, 0, 0));
    drawn("ExtCreatePen.user", ExtCreatePen(7, 1, &solid, 2, runs));
    drawn("ExtCreatePen.wide", ExtCreatePen(0, 3, &solid, 0, 0));
    drawn("ExtCreatePen.count", ExtCreatePen(0, 1, &solid, 2, runs));
}

/* 戻り値と、呼んだ後の最後のエラー。 */
static void told(const char *name, DWORD value) {
    DWORD error = GetLastError();
    line(name, value);
    line("  error", error);
    SetLastError(0);
}

/* 道具の種類と、UnrealizeObject の答え。 */
static void kinds(void) {
    HPEN pen = CreatePen(0, 1, 0);
    HBRUSH brush = CreateSolidBrush(0);
    told("GetObjectType.pen", GetObjectType(pen));
    told("GetObjectType.brush", GetObjectType(brush));
    told("GetObjectType.dc", GetObjectType(dc));
    told("GetObjectType.stock.pen", GetObjectType(GetStockObject(7)));
    told("GetObjectType.null", GetObjectType(0));
    told("UnrealizeObject.brush", UnrealizeObject(brush));
    told("UnrealizeObject.pen", UnrealizeObject(pen));
    told("UnrealizeObject.stock", UnrealizeObject(GetStockObject(0)));
    told("UnrealizeObject.null", UnrealizeObject(0));
    DeleteObject(pen);
    told("GetObjectType.deleted", GetObjectType(pen));
    DeleteObject(brush);
}

/* 太いペンで、同じ四角形を他の呼び方と継ぎの限りで描く。 */
static void corners(void) {
    static const POINT square[4] = {{3, 3}, {20, 3}, {20, 20}, {3, 20}};
    HPEN pen = CreatePen(0, 5, 0x000000ff);
    HGDIOBJ old;
    PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
    old = SelectObject(dc, pen);
    Polygon(dc, square, 4);
    line("Polygon", 1);
    rows();
#ifndef _WIN64
    /* SetMiterLimit は 32 ビットの版だけで呼ぶ。 */
    PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
    SetMiterLimit(dc, 1.0f, 0);
    Rectangle(dc, 3, 3, 21, 21);
    line("Rectangle.miter1", 1);
    rows();
    SetMiterLimit(dc, 10.0f, 0);
#endif
    PatBlt(dc, 0, 0, SIDE, SIDE, PATCOPY);
    SelectObject(dc, GetStockObject(5));
    Rectangle(dc, 3, 3, 21, 21);
    line("Rectangle.hollow", 1);
    rows();
    SelectObject(dc, GetStockObject(0));
    SelectObject(dc, old);
    DeleteObject(pen);
}

static void brushes(void) {
    static const LOGBRUSH solid = {0, 0x00123456, 0};
    static const LOGBRUSH null = {1, 0x00123456, 0};
    drawn("CreateSolidBrush", CreateSolidBrush(0x00abcdef));
    drawn("CreateHatchBrush", CreateHatchBrush(4, 0x000000ff));
    drawn("CreateHatchBrush.negative", CreateHatchBrush(-1, 0x000000ff));
    drawn("CreateBrushIndirect", CreateBrushIndirect(&solid));
    line("CreateBrushIndirect.null.stock", CreateBrushIndirect(&null) == GetStockObject(5));
}

void entry(void) {
    HBITMAP bitmap;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(0);
    bitmap = CreateBitmap(SIDE, SIDE, 1, 32, 0);
    SelectObject(dc, bitmap);
    SetLastError(0);
    pens();
    brushes();
    corners();
    kinds();
    DeleteDC(dc);
    DeleteObject(bitmap);
    ExitProcess(42);
}
