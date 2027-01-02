/*
 * 伸縮する写像の下の太い PS_INSIDEFRAME のペンの楕円と矩形。行は「図形.写像.太さ.箱.線の種類=画素をまとめた値」。
 * 箱は写像の先の画素で (4,4)-(40,34) などになる論理の矩形。
 */
#include "widen.h"

IMPORT HGDIOBJ WINAPI GetStockObject(int index);

/* 窓の大きさと、表示の大きさ。 */
static const int maps[][4] = {{7, 7, 5, 5}, {7, 7, 10, 10}, {11, 11, 5, 5}, {13, 13, 6, 6}, {416, 336, 200, 160},
    {416, 336, 400, 320}, {1, 1, 2, 3}, {1, 1, 3, 2}, {2, 2, 2, 3}, {8, 8, 5, 5}, {5, 5, 8, 8}};
static const int widths[] = {3, 4, 5, 8};
/* 写像の先の画素の箱。 */
static const int boxes[][4] = {{4, 4, 40, 34}, {5, 7, 30, 41}, {9, 6, 26, 21}};

static void drawn(HDC dc, int shape, int m, int w, int b, int style) {
    HGDIOBJ pen = CreatePen(style, w, 0x000000);
    HGDIOBJ old = SelectObject(dc, pen);
    HGDIOBJ brush = SelectObject(dc, GetStockObject(1));
    DWORD hash = 2166136261u;
    const int *map = maps[m];
    int l = boxes[b][0] * map[0] / map[2], t = boxes[b][1] * map[1] / map[3];
    int r = boxes[b][2] * map[0] / map[2], d = boxes[b][3] * map[1] / map[3];
    int i;
    for (i = 0; i < 48 * 48; i++) {
        pixels[i] = 0xFFFFFF;
    }
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, map[0], map[1], NULL);
    SetViewportExtEx(dc, map[2], map[3], NULL);
    if (shape == 0) {
        Ellipse(dc, l, t, r, d);
    } else {
        Rectangle(dc, l, t, r, d);
    }
    SetMapMode(dc, 1);
    GdiFlush();
    for (i = 0; i < 48 * 48; i++) {
        hash = (hash ^ (pixels[i] & 0xFFFFFF)) * 16777619u;
    }
    SelectObject(dc, brush);
    SelectObject(dc, old);
    DeleteObject(pen);
    num(shape);
    ch('.');
    num(m);
    ch('.');
    num(w);
    ch('.');
    num(b);
    ch('.');
    num(style);
    ch('=');
    num((LONG)hash);
    flush();
}

void entry(void) {
    HDC dc;
    int shape, m, w, b, style;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    for (shape = 0; shape < 2; shape++) {
        for (m = 0; m < 11; m++) {
            for (w = 0; w < 4; w++) {
                for (b = 0; b < 3; b++) {
                    for (style = 0; style <= 6; style += 6) {
                        /* 8/5 倍の太さ 4 は、先の形を測っていない直径 (6.4 画素)。 */
                        if (m == 10 && w == 1) {
                            continue;
                        }
                        /* 箱より大きい内側の枠のペンは、Windows がペンより細く描く形の規則が分かっていない。 */
                        if ((m == 6 || m == 7) && w == 3 && b == 2 && style == 6) {
                            continue;
                        }
                        drawn(dc, shape, m, widths[w], b, style);
                    }
                }
            }
        }
    }
    ExitProcess(42);
}
