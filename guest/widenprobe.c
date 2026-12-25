/* WidenPath の輪郭を測る。 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI Ellipse(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI RoundRect(HDC dc, int left, int top, int right, int bottom, int w, int h);
IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT BOOL WINAPI AbortPath(HDC dc);
IMPORT BOOL WINAPI WidenPath(HDC dc);
IMPORT BOOL WINAPI CloseFigure(HDC dc);
IMPORT int WINAPI GetPath(HDC dc, void *points, void *types, int count);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT int WINAPI SetArcDirection(HDC dc, int direction);
IMPORT HGDIOBJ WINAPI CreatePen(int style, int width, DWORD color);
IMPORT HGDIOBJ WINAPI ExtCreatePen(DWORD style, DWORD width, const void *brush, DWORD count, const DWORD *styles);
IMPORT BOOL WINAPI SetMiterLimit(HDC dc, float limit, float *old);
IMPORT int WINAPI SetMapMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetWindowExtEx(HDC dc, int x, int y, void *old);
IMPORT BOOL WINAPI SetViewportExtEx(HDC dc, int x, int y, void *old);

int _fltused = 1;
static BITMAPINFO256 info;
static POINT points[4096];
static BYTE types[4096];
static char row[70000];
static DWORD used;

static void ch(char c) {
    row[used++] = c;
}
static void num(LONG value) {
    char text[12];
    int at = 0;
    DWORD rest = value < 0 ? 0u - (DWORD)value : (DWORD)value;
    if (value < 0) {
        ch('-');
    }
    do {
        text[at++] = (char)('0' + rest % 10u);
        rest /= 10u;
    } while (rest != 0);
    while (at > 0) {
        ch(text[--at]);
    }
}
static void flush(void) {
    ch('\r');
    ch('\n');
    row[used] = 0;
    put(row);
    used = 0;
}

static DWORD seed;
static LONG next(LONG n) {
    seed = seed * 1103515245u + 12345u;
    return (LONG)((seed >> 16) % (DWORD)n);
}

#define FIGURES 44
static const LONG shapes[][16] = {
    /* 数、閉じるか、点 */
    {4, 0, 1, 1, 8, 2, 3, 9, 12, 12},
    {4, 1, 2, 3, 2, 8, 11, 8, 11, 3},
    {4, 1, 2, 3, 11, 3, 11, 8, 2, 8},
    {3, 1, 6, 22, 6, 6, 18, 6},
    {3, 1, 18, 6, 6, 6, 6, 22},
    {3, 0, 2, 2, 20, 4, 3, 6},
    {6, 1, 2, 2, 20, 2, 20, 10, 10, 10, 10, 20, 2, 20},
    {4, 1, 2, 2, 20, 3, 9, 15, 2, 2},
    {1, 1, 5, 5},
    {2, 1, 4, 4, 15, 9},
    {4, 0, 2, 2, 6, 4, 10, 6, 18, 10},
    {3, 0, 2, 2, 20, 2, 8, 2},
    {3, 1, 2, 2, 20, 2, 8, 2},
    {5, 0, 2, 2, 9, 3, 9, 3, 15, 12, 15, 12},
    {4, 0, 2, 2, 20, 3, 9, 15, 2, 2},
    {4, 1, 2, 2, 9, 9, 16, 16, 20, 3},
};

static void figure(HDC dc, LONG which) {
    LONG i, n;
    if (which < 16) {
        const LONG *s = shapes[which];
        MoveToEx(dc, s[2], s[3], NULL);
        if (s[0] == 1) {
            LineTo(dc, s[2], s[3]);
        }
        for (i = 1; i < s[0]; i++) {
            LineTo(dc, s[2 + 2 * i], s[3 + 2 * i]);
        }
        if (s[1]) {
            CloseFigure(dc);
        }
    } else if (which == 16) {
        Ellipse(dc, 2, 3, 12, 9);
    } else if (which == 17) {
        Ellipse(dc, 2, 3, 30, 28);
    } else if (which == 18) {
        SetArcDirection(dc, 2);
        Ellipse(dc, 2, 3, 24, 19);
        SetArcDirection(dc, 1);
    } else if (which == 19) {
        RoundRect(dc, 2, 3, 30, 24, 9, 11);
    } else {
        seed = (DWORD)which * 977u;
        n = 3 + which % 3;
        MoveToEx(dc, next(30), next(30), NULL);
        for (i = 1; i < n; i++) {
            LONG x = next(30);
            LineTo(dc, x, next(30));
        }
        if (which >= 28) {
            CloseFigure(dc);
        }
    }
}

static void show(HDC dc, const char *tag, LONG a, LONG b, LONG c, LONG which, BOOL ok, DWORD error) {
    int i, n;
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, 16, 16, NULL);
    SetViewportExtEx(dc, 1, 1, NULL);
    n = GetPath(dc, points, types, 4096);
    SetMapMode(dc, 1);
    while (*tag) {
        ch(*tag++);
    }
    ch('.'); num(a); ch('.'); num(b); ch('.'); num(c); ch('.'); num(which); ch('=');
    num(ok); ch(' '); num((LONG)error); ch(' '); num(n);
    for (i = 0; i < n; i++) {
        ch(types[i] == 6 ? 'M' : types[i] == 2 ? ' ' : types[i] == 3 ? 'C' : types[i] == 4 ? 'B' : '?');
        num(points[i].x);
        ch(',');
        num(points[i].y);
    }
    flush();
}

static void widen(HDC dc, const char *tag, LONG a, LONG b, LONG c, LONG which) {
    BOOL ok;
    BeginPath(dc);
    figure(dc, which);
    EndPath(dc);
    SetLastError(7777);
    ok = WidenPath(dc);
    show(dc, tag, a, b, c, which, ok, GetLastError());
    AbortPath(dc);
}

static void with(HDC dc, HGDIOBJ pen, const char *tag, LONG a, LONG b, LONG c, LONG from, LONG to) {
    HGDIOBJ old = SelectObject(dc, pen);
    LONG f;
    for (f = from; f < to; f++) {
        widen(dc, tag, a, b, c, f);
    }
    SelectObject(dc, old);
    DeleteObject(pen);
}

static HGDIOBJ geometric(DWORD style, DWORD width) {
    DWORD brush[3] = {0, 0xFFFFFF, 0};
    return ExtCreatePen(0x10000 | style, width, brush, 0, NULL);
}

void entry(void) {
    HDC dc;
    void *bits = NULL;
    LONG w, c, j;
    static const LONG wide[] = {7, 8, 9, 10, 13, 16, 20, 33, 64, 101};
    static const float limits[] = {1.0f, 1.5f, 2.0f, 3.0f, 20.0f, 1000.0f};
    out = GetStdHandle((DWORD)-11);
    dc = CreateCompatibleDC(NULL);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 32;
    info.header.height = 32;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, &bits, NULL, 0));
    SetLastError(7777);
    w = WidenPath(dc);
    num(w); ch(' '); num((LONG)GetLastError()); flush();
    SetLastError(7777);
    w = WidenPath(NULL);
    num(w); ch(' '); num((LONG)GetLastError()); flush();
    BeginPath(dc);
    SetLastError(7777);
    w = WidenPath(dc);
    num(w); ch(' '); num((LONG)GetLastError()); flush();
    AbortPath(dc);
    BeginPath(dc);
    EndPath(dc);
    SetLastError(7777);
    w = WidenPath(dc);
    num(w); ch(' '); num((LONG)GetLastError());
    ch(' '); num(GetPath(dc, points, types, 0)); flush();
    AbortPath(dc);
    /* 平坦にした図形そのもの (幅の無い輪郭)。 */
    for (w = 1; w <= 6; w++) {
        for (c = 0; c < 3; c++) {
            for (j = 0; j < 3; j++) {
                with(dc, geometric((DWORD)(c << 8 | j << 12), (DWORD)w), "g", w, c, j, 0, FIGURES);
            }
        }
        with(dc, CreatePen(0, w, 0xFFFFFF), "solid", w, 0, 0, 0, FIGURES);
    }
    for (w = 0; w < 7; w++) {
        with(dc, CreatePen((int)w, 1, 0xFFFFFF), "style", w, 1, 0, 0, 3);
        with(dc, geometric((DWORD)w, 3), "gstyle", w, 3, 0, 0, 3);
        with(dc, ExtCreatePen((DWORD)w, 1, (DWORD[3]){0, 0xFFFFFF, 0}, 0, NULL), "cosmetic", w, 1, 0, 0, 3);
    }
    with(dc, CreatePen(6, 4, 0xFFFFFF), "style", 6, 4, 0, 0, 3);
    for (w = 0; w < 10; w++) {
        for (c = 0; c < 3; c++) {
            with(dc, geometric((DWORD)(c << 8 | c << 12), (DWORD)wide[w]), "wide", wide[w], c, c, 0, 8);
        }
    }
    for (w = 0; w < 6; w++) {
        SetMiterLimit(dc, limits[w], NULL);
        with(dc, geometric(0x2200, 4), "limit", w, 4, 0, 0, FIGURES);
        with(dc, geometric(0x2200, 5), "limit", w, 5, 0, 0, FIGURES);
    }
    ExitProcess(42);
}
