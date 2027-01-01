/*
 * 伸縮する写像の下の太いペンの形。「dot.写像.太さ.ペン=返り値 エラー 点の数 点の並び」の点は 1/16 画素。長さ 0 の線を WidenPath で
 * 太らせるとペンの先の輪になる。line は原点から四つの向きへの線。書き方は widenpath.c と同じ。
 */
#include "widen.h"

/* 窓の大きさと表示の大きさ。 */
static const LONG maps[][4] = {{2, 2, 1, 1},  {2, 2, 3, 3},        {2, 2, 5, 5},        {3, 3, 1, 1}, {8, 8, 7, 7},
                               {1, 1, 2, 3},  {1, 1, 3, 1},        {416, 336, 200, 160}, {416, 336, 400, 320}};
static const LONG widths[] = {2, 3, 4, 6, 8, 12, 16, 24};

static void scaled(HDC dc, int m) {
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, maps[m][0], maps[m][1], NULL);
    SetViewportExtEx(dc, maps[m][2], maps[m][3], NULL);
}

static void widen_line(HDC dc, int m, int w, int kind, int x, int y, const char *tag) {
    HGDIOBJ pen = kind == 0 ? CreatePen(0, w, 0xFFFFFF) : geometric(0, (DWORD)w);
    HGDIOBJ old = SelectObject(dc, pen);
    BOOL ok;
    DWORD error;
    scaled(dc, m);
    BeginPath(dc);
    MoveToEx(dc, 0, 0, NULL);
    LineTo(dc, x, y);
    EndPath(dc);
    SetLastError(7777);
    ok = WidenPath(dc);
    error = GetLastError();
    name(tag, m, w, kind);
    ch('=');
    num(ok);
    ch(' ');
    num((LONG)error);
    ch(' ');
    list(sixteenths(dc));
    AbortPath(dc);
    SelectObject(dc, old);
    DeleteObject(pen);
}

void entry(void) {
    HDC dc;
    int m, w, kind;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    for (m = 0; m < 9; m++) {
        for (w = 0; w < 8; w++) {
            for (kind = 0; kind < 2; kind++) {
                widen_line(dc, m, widths[w], kind, 0, 0, "dot");
            }
            widen_line(dc, m, widths[w], 1, 160, 0, "across");
            widen_line(dc, m, widths[w], 1, 0, 160, "down");
            widen_line(dc, m, widths[w], 1, 160, 160, "diagonal");
            widen_line(dc, m, widths[w], 1, 160, 48, "slope");
        }
    }
    ExitProcess(42);
}
