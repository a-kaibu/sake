/* WidenPath のゲスト (widenpath・widenscatter・widenblend) が使う、図形・書き出し・ペン。 */
#ifndef SAKE_GUEST_WIDEN_H
#define SAKE_GUEST_WIDEN_H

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

IMPORT BOOL WINAPI StrokePath(HDC dc);
IMPORT BOOL WINAPI StrokeAndFillPath(HDC dc);
IMPORT BOOL WINAPI FlattenPath(HDC dc);
IMPORT BOOL WINAPI PolyBezierTo(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI PolyBezier(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI Polyline(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI Polygon(HDC dc, const void *points, int count);
IMPORT BOOL WINAPI Rectangle(HDC dc, int left, int top, int right, int bottom);
IMPORT BOOL WINAPI Arc(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI Pie(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI ArcTo(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT BOOL WINAPI SetWindowOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT BOOL WINAPI SetViewportOrgEx(HDC dc, int x, int y, POINT *old);
IMPORT int WINAPI SetROP2(HDC dc, int mode);

int _fltused = 1;
static BITMAPINFO256 info;
static POINT points[4096];
static BYTE types[4096];
static char row[70000];
static DWORD used;

static inline void ch(char c) {
    row[used++] = c;
}
static inline void num(LONG value) {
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
static inline void flush(void) {
    ch('\r');
    ch('\n');
    row[used] = 0;
    put(row);
    used = 0;
}

static DWORD seed;
static inline LONG next(LONG n) {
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

static inline void figure(HDC dc, LONG which) {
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

/* 同じ形の結果をまとめた値。 */
static DWORD mixed;
/* 描く面の画素。 */
static DWORD *pixels;

static inline void mix(LONG value) {
    mixed ^= (DWORD)value;
    mixed = (mixed << 5 | mixed >> 27) * 16777619u;
}

/* 絵の画素をまとめる。 */
static inline void mix_pixels(int count, DWORD mask) {
    int i;
    mixed = 2166136261u;
    for (i = 0; i < count; i++) {
        mix((LONG)(pixels[i] & mask));
    }
}

static inline void name(const char *tag, LONG a, LONG b, LONG c) {
    while (*tag) {
        ch(*tag++);
    }
    ch('.'); num(a); ch('.'); num(b); ch('.'); num(c);
}

static inline void mixed_row(const char *tag, LONG a, LONG b, LONG c, char mark) {
    int i;
    name(tag, a, b, c);
    ch(mark);
    ch('=');
    for (i = 28; i >= 0; i -= 4) {
        ch("0123456789ABCDEF"[(mixed >> i) & 15]);
    }
    flush();
}

/* 1/16 画素の単位で読んだパスの点の数。 */
static inline int sixteenths(HDC dc) {
    int n;
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, 16, 16, NULL);
    SetViewportExtEx(dc, 1, 1, NULL);
    n = GetPath(dc, points, types, 4096);
    SetMapMode(dc, 1);
    return n;
}

static inline void list(int n) {
    int i;
    num(n);
    for (i = 0; i < n; i++) {
        ch(types[i] == 6 ? 'M' : types[i] == 2 ? ' ' : types[i] == 3 ? 'C' : types[i] == 4 ? 'B' : 'D');
        num(points[i].x);
        ch(',');
        num(points[i].y);
    }
    flush();
}

/* 記録の途中のパスを終えて太らせ、全ての点を書く。 */
static inline void widened(HDC dc, const char *tag, LONG a, LONG b, LONG c) {
    BOOL ok;
    DWORD error;
    EndPath(dc);
    SetLastError(7777);
    ok = WidenPath(dc);
    error = GetLastError();
    name(tag, a, b, c);
    ch('=');
    num(ok); ch(' '); num((LONG)error); ch(' ');
    list(sixteenths(dc));
    AbortPath(dc);
}

static inline void with(HDC dc, HGDIOBJ pen, const char *tag, LONG a, LONG b, LONG c, LONG from, LONG to) {
    HGDIOBJ old = SelectObject(dc, pen);
    LONG f;
    int i, n;
    mixed = 2166136261u;
    for (f = from; f < to; f++) {
        BeginPath(dc);
        figure(dc, f);
        EndPath(dc);
        mix(WidenPath(dc));
        n = sixteenths(dc);
        mix(n);
        for (i = 0; i < n; i++) {
            mix(types[i]);
            mix(points[i].x);
            mix(points[i].y);
        }
        AbortPath(dc);
    }
    mixed_row(tag, a, b, c, '#');
    SelectObject(dc, old);
    DeleteObject(pen);
}

static inline HGDIOBJ geometric(DWORD style, DWORD width) {
    DWORD brush[3] = {0, 0x3060C0, 0};
    return ExtCreatePen(0x10000 | style, width, brush, 0, NULL);
}

static inline HGDIOBJ cosmetic(DWORD style) {
    DWORD brush[3] = {0, 0xFFFFFF, 0};
    return ExtCreatePen(style, 1, brush, 0, NULL);
}

/* 測るための一つの図形。 */
static inline void special(HDC dc, LONG which) {
    static const LONG curves[][8] = {
        {2, 2, 3, 2, 3, 3, 4, 3},
        {2, 2, 3, 2, 4, 3, 5, 4},
        {2, 9, 9, 2, 16, 16, 25, 5},
        {5, 5, 5, 5, 20, 9, 20, 9},
        {5, 20, 25, 3, 0, 3, 20, 20},
        {5, 5, 5, 5, 5, 5, 9, 5},
    };
    static const LONG corners[][6] = {
        /* 尖りの先が 1/16 画素の真ん中に来る折れ目。 */
        {2, 25, 8, 18, 6, 15},
        {8, 25, 2, 18, 4, 15},
        {2, 5, 8, 12, 6, 15},
        {8, 5, 2, 12, 4, 15},
        {25, 2, 18, 8, 15, 6},
        {25, 8, 18, 2, 15, 4},
        {5, 2, 12, 8, 15, 6},
        {5, 8, 12, 2, 15, 4},
    };
    if (which < 6) {
        PolyBezier(dc, curves[which], 4);
    } else if (which < 14) {
        const LONG *c = corners[which - 6];
        MoveToEx(dc, c[0], c[1], NULL);
        LineTo(dc, c[2], c[3]);
        LineTo(dc, c[4], c[5]);
    } else if (which == 14) {
        MoveToEx(dc, 9, 7, NULL);
        LineTo(dc, 9, 7);
    } else if (which == 15) {
        Arc(dc, 3, 4, 28, 24, 30, 2, 4, 30);
    } else if (which == 16) {
        MoveToEx(dc, 2, 2, NULL);
        ArcTo(dc, 3, 4, 28, 24, 30, 2, 4, 30);
        LineTo(dc, 20, 3);
    } else if (which == 17) {
        Pie(dc, 3, 4, 28, 24, 30, 2, 4, 30);
    } else if (which == 18) {
        Rectangle(dc, 3, 4, 20, 13);
        figure(dc, 0);
        Ellipse(dc, 5, 5, 20, 16);
    } else if (which == 19) {
        PolyBezier(dc, curves[0], 4);
        CloseFigure(dc);
    } else {
        PolyBezier(dc, curves[2], 4);
        CloseFigure(dc);
    }
}


static inline void clean(HDC dc) {
    PatBlt(dc, 0, 0, 48, 48, 0x00FF0062u);
}

static inline void picture(const char *tag, LONG a, LONG b, LONG c) {
    GdiFlush();
    mix_pixels(48 * 48, 0xFFFFFFu);
    mixed_row(tag, a, b, c, '*');
}

/* 太いペンで図形を直に描く。 */
static inline void shape(HDC dc, LONG which) {
    static const LONG spots[] = {5, 6, 30, 9, 12, 28, 40, 40};
    if (which == 0) {
        Rectangle(dc, 6, 7, 33, 29);
    } else if (which == 1) {
        Ellipse(dc, 6, 7, 33, 29);
    } else if (which == 2) {
        RoundRect(dc, 6, 7, 40, 29, 11, 9);
    } else if (which == 3) {
        Polygon(dc, spots, 4);
    } else if (which == 4) {
        Polyline(dc, spots, 4);
    } else if (which == 5) {
        PolyBezier(dc, spots, 4);
    } else if (which == 6) {
        Arc(dc, 6, 7, 33, 29, 40, 2, 4, 40);
    } else if (which == 7) {
        Pie(dc, 6, 7, 33, 29, 40, 2, 4, 40);
    } else if (which == 8) {
        MoveToEx(dc, 4, 5, NULL);
        ArcTo(dc, 6, 7, 33, 29, 40, 2, 4, 40);
        LineTo(dc, 44, 44);
    } else if (which == 9) {
        Rectangle(dc, 6, 7, 9, 9);
    } else {
        Rectangle(dc, 6, 7, 7, 8);
    }
}

/* 48x48 の `bits` ビットの面を持つ DC。 */
static inline HDC canvas(WORD bits) {
    HDC dc = CreateCompatibleDC(NULL);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 48;
    info.header.height = -48;
    info.header.planes = 1;
    info.header.bit_count = bits;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, (void **)&pixels, NULL, 0));
    return dc;
}

#endif
