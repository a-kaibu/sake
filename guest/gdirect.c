/*
 * user32 の RECT の関数の縦断シナリオ: 整数の規則を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT BOOL WINAPI SetRect(void *rect, int l, int t, int r, int b);
IMPORT BOOL WINAPI SetRectEmpty(void *rect);
IMPORT BOOL WINAPI CopyRect(void *dst, const void *src);
IMPORT BOOL WINAPI InflateRect(void *rect, int dx, int dy);
IMPORT BOOL WINAPI OffsetRect(void *rect, int dx, int dy);
IMPORT BOOL WINAPI PtInRect(const void *rect, LONG x, LONG y);
IMPORT BOOL WINAPI IsRectEmpty(const void *rect);
IMPORT BOOL WINAPI UnionRect(void *dst, const void *a, const void *b);
IMPORT BOOL WINAPI IntersectRect(void *dst, const void *a, const void *b);
IMPORT BOOL WINAPI SubtractRect(void *dst, const void *a, const void *b);
IMPORT BOOL WINAPI EqualRect(const void *a, const void *b);

static void show(const char *tag, LONG *rc) {
    int i;
    put(tag);
    put(" ");
    for (i = 0; i < 4; i++) {
        put_hex((DWORD)rc[i]);
    }
    put("\r\n");
}

void entry(void) {
    static LONG a[4];
    static LONG b[4];
    static LONG d[4];
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdirect: start\r\n");
    /* SetRect / CopyRect / InflateRect / OffsetRect */
    ret = (DWORD)SetRect(a, 1, 2, 5, 6);
    line("setrect", ret);
    show("sr", a);
    ret = (DWORD)CopyRect(d, a);
    line("copyrect", ret);
    ret = (DWORD)InflateRect(a, 2, 1);
    line("inflate", ret);
    show("ir", a);
    ret = (DWORD)OffsetRect(a, -1, 3);
    line("offset", ret);
    show("or", a);
    /* SetRectEmpty / IsRectEmpty */
    ret = (DWORD)SetRectEmpty(a);
    line("setempty", ret);
    show("se", a);
    line("isempty.yes", (DWORD)IsRectEmpty(a));
    SetRect(a, 1, 1, 5, 5);
    line("isempty.no", (DWORD)IsRectEmpty(a));
    SetRect(a, 1, 1, 1, 5);
    line("isempty.w0", (DWORD)IsRectEmpty(a));
    SetRect(a, 5, 1, 1, 5);
    line("isempty.neg", (DWORD)IsRectEmpty(a));
    /* PtInRect: 端はどちらに入るか */
    SetRect(a, 2, 2, 6, 6);
    line("pt.in", (DWORD)PtInRect(a, 4, 4));
    line("pt.left", (DWORD)PtInRect(a, 2, 4));
    line("pt.right", (DWORD)PtInRect(a, 6, 4));
    line("pt.top", (DWORD)PtInRect(a, 4, 2));
    line("pt.bottom", (DWORD)PtInRect(a, 4, 6));
    line("pt.out", (DWORD)PtInRect(a, 1, 1));
    /* UnionRect */
    SetRect(a, 0, 0, 4, 4);
    SetRect(b, 2, 2, 8, 6);
    ret = (DWORD)UnionRect(d, a, b);
    line("union", ret);
    show("ur", d);
    /* 重ならない union は */
    SetRect(a, 0, 0, 1, 1);
    SetRect(b, 5, 5, 8, 8);
    ret = (DWORD)UnionRect(d, a, b);
    line("union.apart", ret);
    show("ura", d);
    /* IntersectRect: 重なる・重ならない・接する */
    SetRect(a, 0, 0, 4, 4);
    SetRect(b, 2, 2, 8, 6);
    ret = (DWORD)IntersectRect(d, a, b);
    line("intersect", ret);
    show("xr", d);
    SetRect(a, 0, 0, 2, 2);
    SetRect(b, 2, 2, 4, 4);
    ret = (DWORD)IntersectRect(d, a, b);
    line("intersect.touch", ret);
    show("xt", d);
    SetRect(a, 0, 0, 1, 1);
    SetRect(b, 5, 5, 8, 8);
    ret = (DWORD)IntersectRect(d, a, b);
    line("intersect.apart", ret);
    show("xa", d);
    /* SubtractRect: 様々な切れ方 */
    SetRect(a, 0, 0, 6, 6);
    SetRect(b, 2, 0, 4, 6);
    ret = (DWORD)SubtractRect(d, a, b);
    line("subtract.mid", ret);
    show("sbm", d);
    SetRect(a, 0, 0, 6, 6);
    SetRect(b, 4, 0, 8, 6);
    ret = (DWORD)SubtractRect(d, a, b);
    line("subtract.edge", ret);
    show("sbe", d);
    SetRect(a, 0, 0, 6, 6);
    SetRect(b, 1, 1, 5, 5);
    ret = (DWORD)SubtractRect(d, a, b);
    line("subtract.inside", ret);
    show("sbi", d);
    SetRect(a, 0, 0, 6, 6);
    SetRect(b, 10, 10, 12, 12);
    ret = (DWORD)SubtractRect(d, a, b);
    line("subtract.apart", ret);
    show("sba", d);
    SetRect(a, 0, 0, 6, 6);
    SetRect(b, 0, 0, 6, 6);
    ret = (DWORD)SubtractRect(d, a, b);
    line("subtract.same", ret);
    show("sbs", d);
    /* EqualRect */
    SetRect(a, 1, 2, 3, 4);
    SetRect(b, 1, 2, 3, 4);
    line("equal.yes", (DWORD)EqualRect(a, b));
    SetRect(b, 1, 2, 3, 5);
    line("equal.no", (DWORD)EqualRect(a, b));
    /* NULL */
    line("null.set", (DWORD)SetRect(NULL, 1, 2, 3, 4));
    line("null.inflate", (DWORD)InflateRect(NULL, 1, 1));
    line("null.isempty", (DWORD)IsRectEmpty(NULL));
    put("gdirect: end\r\n");
    ExitProcess(42);
}
