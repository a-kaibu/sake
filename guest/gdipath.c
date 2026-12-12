/*
 * GDI のパス: 記録と問い合わせ・塗りと輪郭・領域の規則を測る。
 * 実機依存の写像は無いので全ての値は機に依らないはず。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI BeginPath(HDC dc);
IMPORT BOOL WINAPI EndPath(HDC dc);
IMPORT BOOL WINAPI AbortPath(HDC dc);
IMPORT BOOL WINAPI CloseFigure(HDC dc);
IMPORT BOOL WINAPI FlattenPath(HDC dc);
IMPORT BOOL WINAPI WidenPath(HDC dc);
IMPORT BOOL WINAPI StrokePath(HDC dc);
IMPORT BOOL WINAPI FillPath(HDC dc);
IMPORT BOOL WINAPI StrokeAndFillPath(HDC dc);
IMPORT BOOL WINAPI SelectClipPath(HDC dc, int mode);
IMPORT int WINAPI GetPath(HDC dc, void *points, void *types, int count);
IMPORT DWORD WINAPI PathToRegion(HDC dc);
IMPORT BOOL WINAPI SetMiterLimit(HDC dc, float limit, float *old);
IMPORT BOOL WINAPI GetMiterLimit(HDC dc, float *out);
IMPORT BOOL WINAPI AngleArc(HDC dc, int x, int y, DWORD radius, float start, float sweep);
IMPORT BOOL WINAPI MoveToEx(HDC dc, int x, int y, void *out);
IMPORT BOOL WINAPI LineTo(HDC dc, int x, int y);
IMPORT BOOL WINAPI Rectangle(HDC dc, int l, int t, int r, int b);
IMPORT BOOL WINAPI Ellipse(HDC dc, int l, int t, int r, int b);

static BITMAPINFO256 info;

static HBITMAP dib32(int w, int h, BYTE **out) {
    info.header.size = sizeof(BITMAPINFOHEADER);
    info.header.width = w;
    info.header.height = h;
    info.header.planes = 1;
    info.header.bit_count = 32;
    info.header.compression = 0;
    return CreateDIBSection(NULL, &info, 0, (void **)out, NULL, 0);
}

typedef struct { LONG x, y; } POINT2;

int _fltused = 1;


static void line2(const char *tag, DWORD a, DWORD b) {
    put(tag);
    put("=");
    put_hex(a);
    put(" ");
    put_hex(b);
    put("\r\n");
}

static void show(const char *tag, HDC dc) {
    POINT2 pts[32];
    BYTE types[32];
    int n = GetPath(dc, NULL, NULL, 0);
    line2(tag, (DWORD)n, 0);
    if (n <= 0 || n > 32) return;
    int k = GetPath(dc, pts, types, n);
    for (int i = 0; i < k; i++) {
        char name[64];
        char *p = name;
        const char *t = tag;
        while (*t) *p++ = *t++;
        *p++ = '.';
        if (i >= 10) *p++ = (char)('0' + i / 10);
        *p++ = (char)('0' + i % 10);
        *p = 0;
        line2(name, (DWORD)pts[i].x, (DWORD)pts[i].y);
        /* 種類は座標の次の行に */
        {
            char *q = name;
            while (*q) q++;
            *q++ = 't';
            *q = 0;
        }
        line2(name, (DWORD)types[i], 0);
    }
}

void WINAPI entry(void) {
    HDC dc;
    float val;
    out = GetStdHandle((DWORD)-11);
    {
        BYTE *bits = NULL;
        HBITMAP bmp = dib32(64, 64, &bits);
        dc = CreateCompatibleDC(NULL);
        SelectObject(dc, bmp);
    }

    /* 順序の規則: パスが無いとき GetPath は -1、描画系は FALSE、AbortPath は TRUE */
    line2("order.getpath.none", (DWORD)GetPath(dc, NULL, NULL, 0), 0);
    line2("order.endpath.none", (DWORD)EndPath(dc), 0);
    line2("order.flatten.none", (DWORD)FlattenPath(dc), 0);
    line2("order.stroke.none", (DWORD)StrokePath(dc), 0);
    line2("order.fill.none", (DWORD)FillPath(dc), 0);
    line2("order.abort.none", (DWORD)AbortPath(dc), 0);

    /* 記録の途中で begin し直すと — 点は捨てられるか */
    BeginPath(dc);
    MoveToEx(dc, 40, 40, NULL);
    LineTo(dc, 41, 41);
    line2("begin.again.mid", (DWORD)BeginPath(dc), 0);
    MoveToEx(dc, 1, 2, NULL);
    EndPath(dc);
    line2("begin.again.count", (DWORD)GetPath(dc, NULL, NULL, 0), 0);
    AbortPath(dc);

    /* 記録の途中では GetPath は -1。EndPath の後は点数 */
    line2("rec.begin", (DWORD)BeginPath(dc), 0);
    line2("rec.begin.again", (DWORD)BeginPath(dc), 0);
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 9, 4);
    LineTo(dc, 5, 11);
    line2("rec.getpath.open", (DWORD)GetPath(dc, NULL, NULL, 0), 0);
    line2("rec.end", (DWORD)EndPath(dc), 0);
    show("rec.lines", dc);

    /* 描画系はパスを消費する — 消費の後 GetPath は -1 */
    line2("use.fill", (DWORD)FillPath(dc), 0);
    line2("use.getpath.after", (DWORD)GetPath(dc, NULL, NULL, 0), 0);

    /* AbortPath は記録を捨てる — 後の EndPath は FALSE */
    BeginPath(dc);
    MoveToEx(dc, 1, 1, NULL);
    LineTo(dc, 2, 2);
    line2("abort.discard", (DWORD)AbortPath(dc), 0);
    line2("abort.end", (DWORD)EndPath(dc), 0);

    /* 楕円の記録 — 13 点で最後は閉じる印 */
    BeginPath(dc);
    Ellipse(dc, 2, 2, 12, 9);
    EndPath(dc);
    show("rec.ellipse", dc);

    /* 矩形の記録 — 4 点で最後は閉じる印 */
    BeginPath(dc);
    Rectangle(dc, 2, 3, 12, 9);
    EndPath(dc);
    show("rec.rect", dc);

    /* CloseFigure は開いている図を閉じる */
    BeginPath(dc);
    MoveToEx(dc, 0, 0, NULL);
    LineTo(dc, 5, 0);
    LineTo(dc, 5, 5);
    line2("close.do", (DWORD)CloseFigure(dc), 0);
    EndPath(dc);
    show("close.fig", dc);

    /* マイタの限界 — 既定と据え直し */
    val = -1.0f;
    line2("miter.get", (DWORD)GetMiterLimit(dc, &val), 0);
    {
        DWORD bits;
        char *p = (char *)&val;
        bits = (DWORD)(BYTE)p[0] | ((DWORD)(BYTE)p[1] << 8) | ((DWORD)(BYTE)p[2] << 16) | ((DWORD)(BYTE)p[3] << 24);
        line2("miter.default", bits, 0);
    }
    val = -1.0f;
    line2("miter.set", (DWORD)SetMiterLimit(dc, 20.0f, &val), 0);
    {
        DWORD bits;
        char *p = (char *)&val;
        bits = (DWORD)(BYTE)p[0] | ((DWORD)(BYTE)p[1] << 8) | ((DWORD)(BYTE)p[2] << 16) | ((DWORD)(BYTE)p[3] << 24);
        line2("miter.old", bits, 0);
    }

    /* AngleArc — 線と円弧のベジェの記録 (30 度から 100 度の掃引) */
    BeginPath(dc);
    MoveToEx(dc, 15, 12, NULL);
    line2("anglearc.do", (DWORD)AngleArc(dc, 28, 24, 21, 30.0f, 100.0f), 0);
    EndPath(dc);
    show("anglearc.rec", dc);
    AbortPath(dc);
    line2("anglearc.neg", (DWORD)AngleArc(dc, 16, 16, (DWORD)-1, 0.0f, 90.0f), 0);
    line2("anglearc.nodc", (DWORD)AngleArc(NULL, 16, 16, 5, 0.0f, 90.0f), 0);

    /* 描画系の成功系 — 三角形で。消費の後は -1 */
    BeginPath(dc);
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 9, 4);
    LineTo(dc, 5, 11);
    CloseFigure(dc);
    EndPath(dc);
    line2("stroke.ok", (DWORD)StrokePath(dc), 0);
    line2("stroke.after", (DWORD)GetPath(dc, NULL, NULL, 0), 0);
    BeginPath(dc);
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 9, 4);
    LineTo(dc, 5, 11);
    CloseFigure(dc);
    EndPath(dc);
    line2("strokefill.ok", (DWORD)StrokeAndFillPath(dc), 0);
    line2("strokefill.after", (DWORD)GetPath(dc, NULL, NULL, 0), 0);
    BeginPath(dc);
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 9, 4);
    LineTo(dc, 5, 11);
    CloseFigure(dc);
    EndPath(dc);
    line2("widen.ok", (DWORD)WidenPath(dc), 0);
    line2("widen.after", (DWORD)(GetPath(dc, NULL, NULL, 0) >= 0), 0);
    AbortPath(dc);

    /* SelectClipPath の後 — パスは残るか */
    BeginPath(dc);
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 9, 4);
    LineTo(dc, 5, 11);
    CloseFigure(dc);
    EndPath(dc);
    line2("selclip.ok", (DWORD)SelectClipPath(dc, 5), 0);
    line2("selclip.after", (DWORD)GetPath(dc, NULL, NULL, 0), 0);
    AbortPath(dc);

    /* PathToRegion — 独立したパスで。領域は残るか */
    BeginPath(dc);
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 9, 4);
    LineTo(dc, 5, 11);
    CloseFigure(dc);
    EndPath(dc);
    line2("pathrgn.ok", (DWORD)(PathToRegion(dc) != 0), 0);
    line2("pathrgn.after", (DWORD)GetPath(dc, NULL, NULL, 0), 0);
    line2("widen.none", (DWORD)WidenPath(dc), 0);
    line2("selclip.none", (DWORD)SelectClipPath(dc, 5), 0);

    /* FlattenPath の成功系 — ベジェを含むパスで */
    BeginPath(dc);
    Ellipse(dc, 2, 2, 12, 9);
    EndPath(dc);
    line2("flatten.ok", (DWORD)FlattenPath(dc), 0);
    line2("flatten.count", (DWORD)GetPath(dc, NULL, NULL, 0), 0);

    /* 末尾が move だけの図は消える — 線の後に move して終わるパス */
    BeginPath(dc);
    MoveToEx(dc, 2, 3, NULL);
    LineTo(dc, 9, 4);
    MoveToEx(dc, 20, 20, NULL);
    EndPath(dc);
    line2("trailing.move.count", (DWORD)GetPath(dc, NULL, NULL, 0), 0);

    /* NULL の DC は FALSE */
    line2("null.begin", (DWORD)BeginPath(NULL), 0);
    line2("null.stroke", (DWORD)StrokePath(NULL), 0);

    DeleteDC(dc);
    ExitProcess(42);
}
