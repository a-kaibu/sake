/*
 * 伸縮する写像の下の太い PS_INSIDEFRAME のペンで描く図形の形 (gdi32)。パスの記録の中の Rectangle・Ellipse・RoundRect・Pie・Arc の点を
 * 1/16 画素で読む。行は「図形.写像.太さ.箱.線の種類=点の数と点」。Castle of the Winds の持ち物の絵は写像 0 の箱 0 で描く。
 */
#include "widen.h"

/* 窓の大きさ、表示の大きさ、窓の原点、表示の原点。 */
static const int maps[][8] = {{1132, 1767, 240, 448, -8, -8, 80, 112}, {1, 1, 1, 1, 0, 0, 0, 0}, {7, 7, 5, 5, 0, 0, 0, 0},
    {416, 336, 200, 160, 0, 0, 0, 0}, {1, 1, 2, 3, 0, 0, 0, 0}, {2, 2, 2, 3, 0, 0, 0, 0}, {16, 16, 1, 1, 0, 0, 0, 0},
    /* 軸を裏返す写像。 */
    {1132, 1767, -240, 448, -8, -8, 180, 112}, {1132, 1767, 240, -448, -8, -8, 80, 312}, {1132, 1767, -240, -448, -8, -8, 180, 312}};
static const int widths[] = {2, 3, 4, 5, 8, 9};
/* 写像の先の画素の箱。 */
static const int boxes[][4] = {{4, 4, 40, 34}, {5, 7, 30, 41}};

IMPORT int WINAPI GetArcDirection(HDC dc);

static void path(HDC dc, int shape, int m, int w, int b, int style) {
    HGDIOBJ pen = CreatePen(style, widths[w], 0);
    HGDIOBJ old = SelectObject(dc, pen);
    const int *map = maps[m];
    int vx = map[2] < 0 ? -map[2] : map[2], vy = map[3] < 0 ? -map[3] : map[3];
    int l = boxes[b][0] * map[0] / vx, t = boxes[b][1] * map[1] / vy;
    int r = boxes[b][2] * map[0] / vx, d = boxes[b][3] * map[1] / vy;
    if (map[0] == 1132 && b == 0) {
        l = 469, t = 769, r = 537, d = 821;
    }
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, map[0], map[1], NULL);
    SetViewportExtEx(dc, map[2], map[3], NULL);
    SetWindowOrgEx(dc, map[4], map[5], NULL);
    SetViewportOrgEx(dc, map[6], map[7], NULL);
    BeginPath(dc);
    if (shape == 0) {
        Rectangle(dc, l, t, r, d);
    } else if (shape == 1) {
        Ellipse(dc, l, t, r, d);
    } else if (shape == 2) {
        RoundRect(dc, l, t, r, d, (r - l) / 3, (d - t) / 2);
    } else if (shape == 3) {
        Pie(dc, l, t, r, d, r, t, l, t);
    } else {
        Arc(dc, l, t, r, d, r, t, l, d);
    }
    EndPath(dc);
    SetWindowOrgEx(dc, 0, 0, NULL);
    SetViewportOrgEx(dc, 0, 0, NULL);
    name("p", shape, m, w);
    ch('.');
    num(b);
    ch('.');
    num(style);
    ch('.');
    num(GetArcDirection(dc));
    ch('=');
    list(sixteenths(dc));
    AbortPath(dc);
    SelectObject(dc, old);
    DeleteObject(pen);
}

void entry(void) {
    HDC dc;
    int shape, m, w, b, style;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    for (shape = 0; shape < 5; shape++) {
        for (m = 0; m < 7; m++) {
            for (w = 0; w < 6; w++) {
                for (b = 0; b < 2; b++) {
                    for (style = 0; style <= 6; style += 6) {
                        path(dc, shape, m, w, b, style);
                    }
                }
            }
        }
    }
    /* 時計回りの図形と、軸を裏返す写像は、奇数の直径になる太さ 9 と、横だけ奇数の太さ 8 で測る。 */
    for (shape = 0; shape < 5; shape++) {
        for (m = 0; m < 10; m++) {
            if (m != 0 && m < 7) {
                continue;
            }
            for (w = 4; w < 6; w++) {
                for (style = 1; style <= 2; style++) {
                    SetArcDirection(dc, style);
                    path(dc, shape, m, w, style - 1, 6);
                }
            }
        }
    }
    ExitProcess(42);
}
