/*
 * 伸縮する写像の太いペンで引く画素と、太さの境目の形。「line.写像.太さ.ペン#=画素をまとめた値」は CreatePen (0) と幾何のペン (1) の折れ線と
 * 一本の線、「edge.番号.太さ.ペン=...」と「one.写像.0.ペン=...」はペンの先の輪。書き方は widenpath.c と同じ。
 */
#include "widen.h"

static const LONG maps[][4] = {{2, 2, 1, 1},  {2, 2, 3, 3},        {2, 2, 5, 5},        {3, 3, 1, 1},       {8, 8, 7, 7},
                               {1, 1, 2, 3},  {1, 1, 3, 1},        {416, 336, 200, 160}, {416, 336, 400, 320}};
static const LONG widths[] = {1, 2, 3, 4, 6, 8, 12, 16};
/* 直径が 6.5 画素と 7 画素の前後と、1/16 画素の真ん中。 */
static const LONG edges[][4] = {{8, 8, 25, 25}, {8, 8, 26, 26}, {8, 8, 27, 27}, {8, 8, 28, 28}, {8, 8, 29, 29}, {32, 32, 1, 1},
                                {32, 32, 3, 3}, {64, 64, 13, 13}};

static void scaled(HDC dc, const LONG *map) {
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, map[0], map[1], NULL);
    SetViewportExtEx(dc, map[2], map[3], NULL);
}

static HGDIOBJ pen_of(int kind, int w) {
    return kind == 0 ? CreatePen(0, w, 0x000000) : geometric(0, (DWORD)w);
}

static void dot(HDC dc, const LONG *map, int w, int kind, int number, const char *tag) {
    HGDIOBJ pen = pen_of(kind, w);
    HGDIOBJ old = SelectObject(dc, pen);
    BOOL ok;
    scaled(dc, map);
    BeginPath(dc);
    MoveToEx(dc, 0, 0, NULL);
    LineTo(dc, 0, 0);
    EndPath(dc);
    ok = WidenPath(dc);
    name(tag, number, w, kind);
    ch('=');
    num(ok);
    ch(' ');
    list(sixteenths(dc));
    AbortPath(dc);
    SelectObject(dc, old);
    DeleteObject(pen);
}

static void lines(HDC dc, int m, int w, int kind) {
    HGDIOBJ pen = pen_of(kind, w);
    HGDIOBJ old = SelectObject(dc, pen);
    static const LONG at[][2] = {{4, 4}, {40, 7}, {33, 39}, {9, 33}, {22, 13}};
    POINT line[5];
    int i;
    for (i = 0; i < 48 * 48; i++) {
        pixels[i] = 0xFFFFFF;
    }
    scaled(dc, maps[m]);
    for (i = 0; i < 5; i++) {
        line[i].x = at[i][0] * maps[m][0] / maps[m][2];
        line[i].y = at[i][1] * maps[m][1] / maps[m][3];
    }
    Polyline(dc, line, 5);
    MoveToEx(dc, line[4].x, line[4].y, NULL);
    LineTo(dc, line[0].x, line[2].y);
    SetMapMode(dc, 1);
    GdiFlush();
    mix_pixels(48 * 48, 0xFFFFFF);
    mixed_row("line", m, w, kind, '#');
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
                lines(dc, m, widths[w], kind);
            }
        }
    }
    for (m = 0; m < 9; m++) {
        for (kind = 0; kind < 2; kind++) {
            dot(dc, maps[m], 1, kind, m, "one");
        }
    }
    for (m = 0; m < 8; m++) {
        for (w = 1; w <= 3; w++) {
            for (kind = 0; kind < 2; kind++) {
                dot(dc, edges[m], w == 3 ? 5 : w, kind, m, "edge");
            }
        }
    }
    ExitProcess(42);
}
