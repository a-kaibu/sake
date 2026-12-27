/*
 * x64 のアプリがパスを記録して読み出すシナリオ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値 (ハンドル)
 * を含めない。
 */
#include "out.h"

typedef void *HDC;
typedef unsigned char BYTE;
typedef struct {
    LONG x, y;
} POINT;

IMPORT HDC WINAPI CreateCompatibleDC(HDC dc);
IMPORT BOOL WINAPI DeleteDC(HDC dc);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
#ifndef _WIN64
IMPORT BOOL WINAPI PolyBezierTo(HDC dc, const POINT *points, DWORD count);
#endif
IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT BOOL WINAPI AbortPath(HDC dc);
IMPORT BOOL WINAPI CloseFigure(HDC dc);
IMPORT BOOL WINAPI FlattenPath(HDC dc);
IMPORT int WINAPI GetPath(HDC dc, POINT *points, BYTE *types, int count);
IMPORT BOOL WINAPI GetMiterLimit(HDC dc, float *limit);
#ifndef _WIN64
IMPORT BOOL WINAPI SetMiterLimit(HDC dc, float limit, float *old);
#endif

/* 浮動小数点の定数を渡すと、リンクに要る印。 */
int _fltused;

#define ROOM 256

/* 呼び出し一つの答えと、それが残す最後のエラー。 */
#define TOLD(name, call)                                  \
    do {                                                  \
        DWORD answer;                                     \
        SetLastError(0);                                  \
        answer = (DWORD)(call);                           \
        line(name, answer);                               \
        line("  error", GetLastError());                  \
    } while (0)

static HDC dc;

/* パスの点と型を書く。 */
static void read(const char *name, int count) {
    static POINT points[ROOM];
    static BYTE types[ROOM];
    int at, found;
    SetLastError(0);
    found = GetPath(dc, points, types, count);
    line(name, (DWORD)found);
    line("  error", GetLastError());
    for (at = 0; at < found && count; at++) {
        put(" ");
        put_hex((DWORD)points[at].x);
        put(",");
        put_hex((DWORD)points[at].y);
        put(",");
        put_hex(types[at]);
        put("\r\n");
    }
}

static void recorded(void) {
#ifndef _WIN64
    static const POINT curve[] = {{30, 0}, {40, 20}, {20, 30}};
#endif
    TOLD("endfirst", EndPath(dc));
    TOLD("closefirst", CloseFigure(dc));
    TOLD("flattenfirst", FlattenPath(dc));
    read("nopath", 0);
    TOLD("abortnothing", AbortPath(dc));
    TOLD("begin", BeginPath(dc));
    MoveToEx(dc, 1, 2, 0);
    LineTo(dc, 20, 2);
#ifndef _WIN64
    PolyBezierTo(dc, curve, 3);
#endif
    Rectangle(dc, 3, 4, 12, 9);
    TOLD("close", CloseFigure(dc));
    TOLD("closeagain", CloseFigure(dc));
    read("unfinished", 0);
    TOLD("end", EndPath(dc));
    read("count", 0);
    read("small", 2);
    read("points", ROOM);
    read("negative", -1);
    TOLD("badpoints", GetPath(dc, 0, 0, ROOM));
    TOLD("flatten", FlattenPath(dc));
    read("flat", 0);
    TOLD("abort", AbortPath(dc));
    read("aborted", 0);
}

static void nulls(void) {
    float limit = 0.0f;
    POINT point;
    BYTE type;
    TOLD("beginnull", BeginPath(0));
    TOLD("endnull", EndPath(0));
    TOLD("abortnull", AbortPath(0));
    TOLD("closenull", CloseFigure(0));
    TOLD("flattennull", FlattenPath(0));
    TOLD("getnull", GetPath(0, &point, &type, 1));
    TOLD("miternull", GetMiterLimit(0, &limit));
}

static void miter(void) {
    float limit = 0.0f;
    TOLD("miter", GetMiterLimit(dc, &limit));
    line("  limit", (DWORD)limit);
    TOLD("miterbad", GetMiterLimit(dc, 0));
#ifndef _WIN64
    TOLD("set", SetMiterLimit(dc, 2.0f, &limit));
    line("  old", (DWORD)limit);
    TOLD("setlow", SetMiterLimit(dc, 0.5f, 0));
    TOLD("setnull", SetMiterLimit(0, 2.0f, 0));
    TOLD("setagain", GetMiterLimit(dc, &limit));
    line("  limit", (DWORD)limit);
#endif
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = CreateCompatibleDC(0);
    recorded();
    nulls();
    miter();
    DeleteDC(dc);
    ExitProcess(42);
}
