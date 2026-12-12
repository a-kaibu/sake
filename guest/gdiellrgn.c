/*
 * GDI の楕円の領域の走査の規則を、いくつもの大きさで測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT HGDIOBJ WINAPI CreateEllipticRgn(int l, int t, int r, int b);
IMPORT DWORD WINAPI GetRegionData(HGDIOBJ rgn, DWORD count, void *data);
IMPORT int WINAPI GetRgnBox(HGDIOBJ rgn, void *rect);

static void data(const char *tag, HGDIOBJ rgn) {
    static DWORD buf[512];
    DWORD n;
    DWORD i;
    DWORD count;
    DWORD *rects;
    for (i = 0; i < 512; i++) {
        buf[i] = 0;
    }
    n = GetRegionData(rgn, sizeof(buf), buf);
    line(tag, n);
    count = buf[2];
    put("n");
    put_hex(count);
    put("\r\n");
    rects = buf + 8;
    for (i = 0; i < count; i++) {
        LONG *rc = (LONG *)(rects + i * 4);
        put("rc ");
        put_hex((DWORD)rc[0]);
        put_hex((DWORD)rc[1]);
        put_hex((DWORD)rc[2]);
        put_hex((DWORD)rc[3]);
        put("\r\n");
    }
}

int WINAPI entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("gdiellrgn: start", 1);

    /* 偶数 x 偶数 (もとの測定と同じ大きさ) */
    data("e8x6", CreateEllipticRgn(0, 0, 8, 6));
    /* 奇数 x 奇数 */
    data("e7x5", CreateEllipticRgn(0, 0, 7, 5));
    data("e9x7", CreateEllipticRgn(0, 0, 9, 7));
    /* 小さい円 */
    data("e5x5", CreateEllipticRgn(0, 0, 5, 5));
    data("e4x4", CreateEllipticRgn(0, 0, 4, 4));
    data("e3x3", CreateEllipticRgn(0, 0, 3, 3));
    data("e2x2", CreateEllipticRgn(0, 0, 2, 2));
    data("e1x1", CreateEllipticRgn(0, 0, 1, 1));
    /* 大きい */
    data("e16x10", CreateEllipticRgn(0, 0, 16, 10));
    /* 平たい・縦長 */
    data("e10x4", CreateEllipticRgn(0, 0, 10, 4));
    data("e4x10", CreateEllipticRgn(0, 0, 4, 10));
    /* 実測表を広げた大きさ (非対称の行を持つものを含む) */
    data("e17x17", CreateEllipticRgn(0, 0, 17, 17));
    data("e24x40", CreateEllipticRgn(0, 0, 24, 40));
    data("e40x24", CreateEllipticRgn(0, 0, 40, 24));
    /* 位置のずらし (形は同じはず) */
    data("e8x6at35", CreateEllipticRgn(3, 5, 11, 11));
    /* 負の大きさ・空 */
    line("neg", (DWORD)(CreateEllipticRgn(8, 6, 0, 0) != 0));
    line("null", (DWORD)(CreateEllipticRgn(0, 0, 0, 6) != 0));

    line("gdiellrgn: end", 1);
    return 42;
}
