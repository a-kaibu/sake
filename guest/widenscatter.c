/*
 * 太さ・端・継ぎ・点の散らばった図形の WidenPath と、写像の原点の丸め。
 *
 * 「scattered.図形.番号.太さ.端.継ぎ.points.点の数.0.0#=点の並びをまとめた FNV-1a の値」と「origin.番号.横.縦=点の数 点の並び」。点の書き方は widenpath.c と同じ。
 */
#include "widen.h"

/* 端・継ぎ・太さ・点が散らばった図形を太らせる。 */
static void scattered(HDC dc, LONG kind, LONG turn) {
    LONG spots[12];
    LONG i, range = turn % 3 == 0 ? 12 : turn % 3 == 1 ? 40 : 150;
    LONG width = turn % 4 == 0 ? 1 + next(6) : 7 + next(66);
    LONG cap = next(3), join = next(3);
    int n;
    HGDIOBJ old;
    if (kind == 0) {
        cap = 2;
    }
    old = SelectObject(dc, geometric((DWORD)(cap << 8 | join << 12), (DWORD)width));
    for (i = 0; i < 12; i++) {
        spots[i] = next(range);
    }
    BeginPath(dc);
    if (kind == 0) {
        MoveToEx(dc, spots[0], spots[1], NULL);
        LineTo(dc, spots[2], spots[3]);
    } else if (kind == 1) {
        PolyBezier(dc, spots, 4);
    } else if (kind == 2) {
        Polyline(dc, spots, 3 + turn % 3);
        if (next(2)) {
            CloseFigure(dc);
        }
    } else if (kind == 3) {
        MoveToEx(dc, spots[0], spots[1], NULL);
        LineTo(dc, spots[2], spots[3]);
        PolyBezierTo(dc, spots + 4, 3);
        if (next(2)) {
            CloseFigure(dc);
        }
    } else if (kind == 4) {
        Arc(dc, spots[0], spots[1], spots[2], spots[3], spots[4], spots[5], spots[6], spots[7]);
    } else {
        Pie(dc, spots[0], spots[1], spots[2], spots[3], spots[4], spots[5], spots[6], spots[7]);
    }
    EndPath(dc);
    WidenPath(dc);
    n = sixteenths(dc);
    name("scattered", kind, turn, width);
    ch('.'); num(cap); ch('.'); num(join); ch('.');
    mixed = 2166136261u;
    for (i = 0; i < n; i++) {
        mix(types[i]);
        mix(points[i].x);
        mix(points[i].y);
    }
    mixed_row("points", n, 0, 0, '#');
    AbortPath(dc);
    DeleteObject(SelectObject(dc, old));
}

/* 写像の原点の丸め。 */
static void origins(HDC dc, LONG turn) {
    static const LONG ratios[][2] = {{3, 2}, {1, 2}, {5, 2}, {3, -2}, {7, 3}, {10, 7}, {-4, 9}, {100, 33}};
    const LONG *e = ratios[turn % 8];
    LONG across = next(30) - 15, down = next(30) - 15;
    int i;
    BeginPath(dc);
    for (i = 0; i < 12; i++) {
        LONG x = next(200) - 100;
        LineTo(dc, x, next(200) - 100);
    }
    EndPath(dc);
    SetMapMode(dc, turn < 32 ? 8 : 7);
    SetWindowExtEx(dc, e[0], e[0], NULL);
    SetViewportExtEx(dc, e[1], e[1], NULL);
    SetViewportOrgEx(dc, across, down, NULL);
    SetWindowOrgEx(dc, turn % 3, turn % 5, NULL);
    name("origin", turn, across, down);
    ch('=');
    list(GetPath(dc, points, types, 4096));
    SetViewportOrgEx(dc, 0, 0, NULL);
    SetWindowOrgEx(dc, 0, 0, NULL);
    SetMapMode(dc, 1);
    AbortPath(dc);
}

void entry(void) {
    HDC dc;
    LONG kind, turn;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    seed = 2027u;
    for (kind = 0; kind < 6; kind++) {
        for (turn = 0; turn < 150; turn++) {
            scattered(dc, kind, turn);
        }
    }
    for (turn = 0; turn < 48; turn++) {
        origins(dc, turn);
    }
    ExitProcess(42);
}
