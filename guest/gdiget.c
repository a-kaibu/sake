/*
 * GDI の属性を読む関数の縦断シナリオ: 既定と往復と NULL の規則を測る。
 */
#include "out.h"
#include "gdi.h"

IMPORT DWORD WINAPI GetBkColor(HDC dc);
IMPORT DWORD WINAPI GetTextColor(HDC dc);
IMPORT int WINAPI GetBkMode(HDC dc);
IMPORT int WINAPI GetROP2(HDC dc);
IMPORT int WINAPI GetStretchBltMode(HDC dc);
IMPORT int WINAPI GetPolyFillMode(HDC dc);
IMPORT int WINAPI GetClipBox(HDC dc, void *rect);
IMPORT DWORD WINAPI SetBkColor(HDC dc, DWORD color);
IMPORT DWORD WINAPI SetTextColor(HDC dc, DWORD color);
IMPORT int WINAPI SetBkMode(HDC dc, int mode);
IMPORT int WINAPI SetROP2(HDC dc, int mode);
IMPORT int WINAPI SetStretchBltMode(HDC dc, int mode);
IMPORT int WINAPI SetPolyFillMode(HDC dc, int mode);
IMPORT BOOL WINAPI IntersectClipRect(HDC dc, int l, int t, int r, int b);

void entry(void) {
    HDC dstdc;
    static LONG rc[4];
    DWORD ret;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdiget: start\r\n");
    dstdc = CreateCompatibleDC(NULL);
    line("setup", dstdc != NULL);
    /* 既定 */
    put("bkcolor.def ");
    put_hex(GetBkColor(dstdc));
    put("\r\n");
    put("textcolor.def ");
    put_hex(GetTextColor(dstdc));
    put("\r\n");
    line("bkmode.def", (DWORD)GetBkMode(dstdc));
    line("rop2.def", (DWORD)GetROP2(dstdc));
    line("stretch.def", (DWORD)GetStretchBltMode(dstdc));
    line("polyfill.def", (DWORD)GetPolyFillMode(dstdc));
    /* 往復: 立てて読む */
    SetBkColor(dstdc, 0x00112233u);
    put("bkcolor.set ");
    put_hex(GetBkColor(dstdc));
    put("\r\n");
    SetTextColor(dstdc, 0x00445566u);
    put("textcolor.set ");
    put_hex(GetTextColor(dstdc));
    put("\r\n");
    line("bkmode.old", (DWORD)SetBkMode(dstdc, 1));
    line("bkmode.get", (DWORD)GetBkMode(dstdc));
    line("rop2.old", (DWORD)SetROP2(dstdc, 6));
    line("rop2.get", (DWORD)GetROP2(dstdc));
    line("stretch.old", (DWORD)SetStretchBltMode(dstdc, 4));
    line("stretch.get", (DWORD)GetStretchBltMode(dstdc));
    line("polyfill.old", (DWORD)SetPolyFillMode(dstdc, 2));
    line("polyfill.get", (DWORD)GetPolyFillMode(dstdc));
    /* GetClipBox: 何も切り取っていないとき */
    rc[0] = -1; rc[1] = -1; rc[2] = -1; rc[3] = -1;
    ret = (DWORD)GetClipBox(dstdc, rc);
    line("clipbox", ret);
    put("cb ");
    put_hex((DWORD)rc[0]);
    put_hex((DWORD)rc[1]);
    put_hex((DWORD)rc[2]);
    put_hex((DWORD)rc[3]);
    put("\r\n");
    /* 切り取った後 */
    IntersectClipRect(dstdc, 2, 3, 8, 9);
    rc[0] = -1; rc[1] = -1; rc[2] = -1; rc[3] = -1;
    ret = (DWORD)GetClipBox(dstdc, rc);
    line("clipbox.cut", ret);
    put("cc ");
    put_hex((DWORD)rc[0]);
    put_hex((DWORD)rc[1]);
    put_hex((DWORD)rc[2]);
    put_hex((DWORD)rc[3]);
    put("\r\n");
    /* NULL */
    put("bkcolor.null ");
    put_hex(GetBkColor(NULL));
    put("\r\n");
    line("rop2.null", (DWORD)GetROP2(NULL));
    line("clipbox.null", (DWORD)GetClipBox(NULL, rc));
    put("gdiget: end\r\n");
    ExitProcess(42);
}
