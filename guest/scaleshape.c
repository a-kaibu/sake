/*
 * 整数倍でない写像の下の図形 (矩形、楕円、角丸、多角形) の画素。「shape.写像.図形.ペン#=画素をまとめた値」、同じ装置の点へ写像なしで
 * 引いた絵との違いは「same.写像.図形.ペン=違う画素の数」。ペン: 0 無し (ブラシだけ)、1 太さ 0、2 と 3 は太さ 6 の実線と
 * 枠の内側。書き方は widenpath.c と同じ。
 */
#include "widen.h"

IMPORT BOOL WINAPI LPtoDP(HDC dc, POINT *points, int count);

static const LONG maps[][4] = {{2, 2, 1, 1}, {2, 2, 3, 3}, {3, 3, 1, 1}, {8, 8, 7, 7}, {1, 1, 2, 3}, {416, 336, 200, 160}, {416, 336, 400, 320}};
static DWORD under[48 * 48];

static HGDIOBJ pen_of(int kind, int width) {
    static const int styles[] = {5, 0, 0, 6};
    return CreatePen(styles[kind], kind < 2 ? 0 : width, 0);
}

static void draw_one(HDC dc, int which, const POINT *p, POINT corner) {
    switch (which) {
    case 0:
        Rectangle(dc, p[0].x, p[0].y, p[1].x, p[1].y);
        break;
    case 1:
        Ellipse(dc, p[0].x, p[0].y, p[1].x, p[1].y);
        break;
    case 2:
        RoundRect(dc, p[0].x, p[0].y, p[1].x, p[1].y, corner.x, corner.y);
        break;
    default:
        Polygon(dc, p + 2, 4);
        break;
    }
}

static void clear(void) {
    int i;
    GdiFlush();
    for (i = 0; i < 48 * 48; i++) {
        pixels[i] = 0xFFFFFF;
    }
}

static void scene(HDC dc, int m, int which, int kind) {
    static const LONG at[][2] = {{5, 6}, {39, 35}, {8, 9}, {40, 13}, {30, 40}, {11, 31}};
    POINT logical[6], device[6], corner, size;
    HGDIOBJ pen, old;
    DWORD differ = 0;
    int i;
    for (i = 0; i < 6; i++) {
        logical[i].x = at[i][0] * maps[m][0] / maps[m][2] + 1;
        logical[i].y = at[i][1] * maps[m][1] / maps[m][3] + 1;
        device[i] = logical[i];
    }
    corner.x = 11 * maps[m][0] / maps[m][2];
    corner.y = 13 * maps[m][1] / maps[m][3];
    SetMapMode(dc, 8);
    SetWindowExtEx(dc, maps[m][0], maps[m][1], NULL);
    SetViewportExtEx(dc, maps[m][2], maps[m][3], NULL);
    LPtoDP(dc, device, 6);
    size.x = corner.x;
    size.y = corner.y;
    LPtoDP(dc, &size, 1);
    clear();
    pen = pen_of(kind, 6);
    old = SelectObject(dc, pen);
    draw_one(dc, which, logical, corner);
    GdiFlush();
    SelectObject(dc, old);
    DeleteObject(pen);
    SetMapMode(dc, 1);
    for (i = 0; i < 48 * 48; i++) {
        under[i] = pixels[i];
    }
    mix_pixels(48 * 48, 0xFFFFFF);
    mixed_row("shape", m, which, kind, '#');
    if (kind < 2) {
        clear();
        pen = pen_of(kind, 0);
        old = SelectObject(dc, pen);
        draw_one(dc, which, device, size);
        GdiFlush();
        SelectObject(dc, old);
        DeleteObject(pen);
        for (i = 0; i < 48 * 48; i++) {
            differ += under[i] != pixels[i];
        }
        name("same", m, which, kind);
        ch('=');
        num((LONG)differ);
        flush();
    }
}

void entry(void) {
    HDC dc;
    int m, which, kind;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    SelectObject(dc, CreateSolidBrush(0x808080));
    for (m = 0; m < 7; m++) {
        for (which = 0; which < 4; which++) {
            for (kind = 0; kind < 4; kind++) {
                if ((kind == 3 && which != 3) || (m >= 4 && which == 0 && kind == 2) || (which == 2 && kind == 0)) {
                    continue;
                }
                scene(dc, m, which, kind);
            }
        }
    }
    ExitProcess(42);
}
