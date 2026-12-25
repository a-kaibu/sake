/*
 * WidenPath と、太いペンでなぞる図形の規則。
 *
 * 「名前=返り値 最後のエラー 点の数 点の並び」の点は 1/16 画素の単位で、前の字が型 (M は始まり、空白は線、C は閉じる線、
 * B は曲線)。測るときは 16 倍の写像で GetPath を呼ぶ。「名前#=値」は同じ形の結果をまとめた FNV-1a の値で、
 * 「名前*=値」は 48x48 の絵の値。
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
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
IMPORT BOOL WINAPI PolyBezier(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI PolyBezierTo(HDC dc, const void *points, DWORD count);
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

/* 同じ形の結果をまとめた値。 */
static void name(const char *tag, LONG a, LONG b, LONG c) {
    while (*tag) {
        ch(*tag++);
    }
    ch('.'); num(a); ch('.'); num(b); ch('.'); num(c);
}

/* 1/16 画素の単位で読んだパスの点の数。 */
static int sixteenths(HDC dc) {
    int n;
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, 16, 16, NULL);
    SetViewportExtEx(dc, 1, 1, NULL);
    n = GetPath(dc, points, types, 4096);
    SetMapMode(dc, 1);
    return n;
}

static void list(int n) {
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
static HGDIOBJ geometric(DWORD style, DWORD width) {
    DWORD brush[3] = {0, 0x3060C0, 0};
    return ExtCreatePen(0x10000 | style, width, brush, 0, NULL);
}

/* 測るための一つの図形。 */
static void special(HDC dc, LONG which) {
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

static DWORD *pixels;

static void clean(HDC dc) {
    PatBlt(dc, 0, 0, 48, 48, 0x00FF0062u);
}

/* 太いペンで図形を直に描く。 */
static void shape(HDC dc, LONG which) {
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

static void fine(HDC dc) {
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, 16, 16, NULL);
    SetViewportExtEx(dc, 1, 1, NULL);
}

static LONG spot[16];

static void spots(int n, LONG range) {
    int i;
    for (i = 0; i < n; i++) {
        spot[i] = next(range);
    }
    ch('@');
    for (i = 0; i < n; i++) {
        num(spot[i]);
        ch(i + 1 < n ? ',' : '=');
    }
}

static void end(HDC dc) {
    BOOL ok;
    SetMapMode(dc, 1);
    ok = WidenPath(dc);
    num(ok);
    ch(' ');
    list(sixteenths(dc));
    AbortPath(dc);
}

static void look(const char *tag, LONG a, LONG b, LONG c) {
    int x, y;
    GdiFlush();
    name(tag, a, b, c);
    ch('$');
    ch('=');
    for (y = 0; y < 48; y++) {
        for (x = 0; x < 48; x++) {
            DWORD v = pixels[y * 48 + x] & 0xFFFFFFu;
            ch(v == 0xFFFFFFu ? '.' : v == 0x50A020u ? 'b' : v == 0xC06030u ? 'p' : v == 0 ? '0' : v == (0xFFFFFFu ^ 0x50A020u) ? 'B' : v == (0xFFFFFFu ^ 0xC06030u) ? 'P' : v == (0x50A020u ^ 0xC06030u ^ 0xFFFFFFu) ? 'X' : v == (0x50A020u ^ 0xC06030u) ? 'Y' : '?');
        }
        ch('/');
    }
    flush();
}

void entry(void) {
    HDC dc;
    LONG w, c, j, n;
    HGDIOBJ old;
    static const LONG drawn[] = {1, 2, 3, 6, 7};
    out = GetStdHandle((DWORD)-11);
    dc = CreateCompatibleDC(NULL);
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = 48;
    info.header.height = -48;
    info.header.planes = 1;
    info.header.bit_count = 32;
    SelectObject(dc, CreateDIBSection(NULL, &info, 0, (void **)&pixels, NULL, 0));
    seed = 12345u;
    /* 線 */
    for (w = 0; w < 240; w++) {
        LONG width = w % 2 ? 4 : 13;
        old = SelectObject(dc, geometric(0x0100, (DWORD)width));
        ch('L'); num(width);
        spots(4, w < 160 ? 700 : 60);
        BeginPath(dc); fine(dc);
        MoveToEx(dc, spot[0], spot[1], NULL);
        LineTo(dc, spot[2], spot[3]);
        EndPath(dc);
        end(dc);
        DeleteObject(SelectObject(dc, old));
    }
    /* 曲線 */
    for (w = 0; w < 300; w++) {
        LONG width = w % 3 == 0 ? 4 : w % 3 == 1 ? 13 : 64;
        old = SelectObject(dc, geometric(0x0100, (DWORD)width));
        ch('Q'); num(width);
        spots(8, w < 100 ? 700 : w < 200 ? 200 : 40);
        BeginPath(dc); fine(dc);
        PolyBezier(dc, spot, 4);
        EndPath(dc);
        end(dc);
        DeleteObject(SelectObject(dc, old));
    }
    /* 曲線と線の閉じた図形の尖り */
    SetMiterLimit(dc, 1000.0f, NULL);
    for (w = 0; w < 120; w++) {
        LONG width = w % 2 ? 4 : 13;
        old = SelectObject(dc, geometric(0x2200, (DWORD)width));
        ch('K'); num(width);
        spots(10, 500);
        BeginPath(dc); fine(dc);
        PolyBezier(dc, spot, 4);
        LineTo(dc, 1, 1);
        MoveToEx(dc, spot[6], spot[7], NULL);
        LineTo(dc, spot[8], spot[9]);
        PolyBezierTo(dc, spot, 3);
        LineTo(dc, spot[8], spot[9]);
        EndPath(dc);
        end(dc);
        DeleteObject(SelectObject(dc, old));
    }
    /* 折れ線の尖り */
    for (w = 0; w < 200; w++) {
        LONG width = w % 2 ? 4 : 13;
        old = SelectObject(dc, geometric(0x2200, (DWORD)width));
        ch('J'); num(width);
        spots(6, 300);
        BeginPath(dc); fine(dc);
        MoveToEx(dc, spot[0], spot[1], NULL);
        LineTo(dc, spot[2], spot[3]);
        LineTo(dc, spot[4], spot[5]);
        EndPath(dc);
        end(dc);
        DeleteObject(SelectObject(dc, old));
    }
    SetMiterLimit(dc, 10.0f, NULL);
    for (w = 8; w < 34; w += (w == 9 ? 4 : w == 8 ? 1 : 20)) {
        for (c = 0; c < 3; c++) {
            for (j = 8; j < 28; j++) {
                old = SelectObject(dc, geometric((DWORD)(c << 8 | c << 12), (DWORD)w));
                name("wide", w, c, j);
                ch('=');
                BeginPath(dc);
                figure(dc, j);
                EndPath(dc);
                end(dc);
                DeleteObject(SelectObject(dc, old));
            }
        }
    }
    /* 写像の原点の丸め */
    for (w = 0; w < 24; w++) {
        static const LONG ratio[][2] = {{3, 2}, {1, 2}, {5, 2}, {3, -2}};
        const LONG *e = ratio[w % 4];
        LONG across = next(30) - 15, down = next(30) - 15;
        BeginPath(dc); fine(dc);
        for (n = 0; n < 12; n++) {
            LONG x = next(200) - 100;
            LineTo(dc, x, next(200) - 100);
        }
        EndPath(dc);
        SetWindowExtEx(dc, e[0], e[0], NULL);
        SetViewportExtEx(dc, e[1], e[1], NULL);
        SetViewportOrgEx(dc, across, down, NULL);
        SetWindowOrgEx(dc, w % 3, w % 5, NULL);
        name("org", w, across, down);
        ch('=');
        n = GetPath(dc, points, types, 4096);
        list(n);
        SetViewportOrgEx(dc, 0, 0, NULL);
        SetWindowOrgEx(dc, 0, 0, NULL);
        list(sixteenths(dc));
        AbortPath(dc);
    }
    /* 絵 */
    for (w = 0; w < 5; w++) {
        for (c = 0; c < 3; c += 2) {
            HGDIOBJ brush = SelectObject(dc, CreateSolidBrush(0x20A050));
            old = SelectObject(dc, geometric((DWORD)(c << 8 | c << 12), (DWORD)drawn[w]));
            clean(dc); shape(dc, 1); look("ellipse", drawn[w], c, 0);
            clean(dc); shape(dc, 7); look("pie", drawn[w], c, 0);
            clean(dc); shape(dc, 5); look("bezier", drawn[w], c, 0);
            for (j = 7; j >= 6; j--) {
                SetROP2(dc, (int)j);
                clean(dc); shape(dc, 0); look("rectangle", drawn[w], c, j);
                clean(dc); shape(dc, 1); look("ellipse", drawn[w], c, j);
                clean(dc); shape(dc, 3); look("polygon", drawn[w], c, j);
            }
            SetROP2(dc, 13);
            for (j = 13; j >= 7; j -= 6) {
                SetROP2(dc, (int)j);
                clean(dc);
                BeginPath(dc); special(dc, 18); EndPath(dc);
                StrokeAndFillPath(dc); look("both", drawn[w], c, j);
            }
            SetROP2(dc, 13);
            DeleteObject(SelectObject(dc, old));
            DeleteObject(SelectObject(dc, brush));
        }
    }
    ExitProcess(42);
}
