/*
 * 太い PS_INSIDEFRAME のペンの、楕円・角の丸い矩形・扇形・弓形・弧。行は「図形.太さ.箱.ペン.写像=画素をまとめた値」。
 * 箱の 4 からは、太さの前後の幅と高さの小さい箱。写像は 0 がそのまま、1 が 2 倍、2 が 3/2 倍、3 が時計回り。
 */
#include "widen.h"

IMPORT BOOL WINAPI Chord(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);
IMPORT HGDIOBJ WINAPI GetStockObject(int index);

static const LONG boxes[][4] = {{4, 4, 34, 26}, {5, 3, 36, 26}, {8, 8, 21, 19}, {8, 8, 19, 38}};
static const LONG widths[] = {2, 3, 4, 5, 8, 9};

static HGDIOBJ pen_of(int kind, int style, int w) {
    static const DWORD brush[3] = {0, 0x000000, 0};
    return kind == 0 ? CreatePen(style, w, 0x000000) : ExtCreatePen(0x00010000u | (DWORD)style, (DWORD)w, brush, 0, NULL);
}

static void drawn(HDC dc, int shape, int kind, int w, const LONG *box, int map) {
    HGDIOBJ pen = pen_of(kind, 6, w);
    HGDIOBJ old = SelectObject(dc, pen);
    HGDIOBJ brush = SelectObject(dc, GetStockObject(1));
    DWORD hash = 2166136261u;
    int l = box[0], t = box[1], r = box[2], b = box[3], i;
    for (i = 0; i < 48 * 48; i++) {
        pixels[i] = 0xFFFFFF;
    }
    if (map == 1 || map == 2) {
        SetMapMode(dc, 8);
        SetWindowExtEx(dc, 2, 2, NULL);
        SetViewportExtEx(dc, map == 1 ? 4 : 3, map == 1 ? 4 : 3, NULL);
        l /= 2, t /= 2, r = r * 2 / 3, b = b * 2 / 3;
    }
    if (map == 3) {
        SetArcDirection(dc, 2);
    }
    if (shape == 0) {
        Ellipse(dc, l, t, r, b);
    } else if (shape == 1) {
        RoundRect(dc, l, t, r, b, 12, 12);
    } else if (shape == 2) {
        Pie(dc, l, t, r, b, 40, 2, 3, 30);
    } else if (shape == 3) {
        Chord(dc, l, t, r, b, 40, 2, 3, 30);
    } else {
        Arc(dc, l, t, r, b, 40, 2, 3, 30);
    }
    SetMapMode(dc, 1);
    SetArcDirection(dc, 1);
    GdiFlush();
    for (i = 0; i < 48 * 48; i++) {
        hash = (hash ^ (pixels[i] & 0xFFFFFF)) * 16777619u;
    }
    SelectObject(dc, brush);
    SelectObject(dc, old);
    DeleteObject(pen);
    num(shape);
    ch('.');
    num(w);
    ch('.');
    num(box[2] - box[0]);
    ch('x');
    num(box[3] - box[1]);
    ch('.');
    num(kind);
    ch('.');
    num(map);
    ch('=');
    num((LONG)hash);
    flush();
}

/* 図形 `shape` を全ての太さ・ペン・箱・写像で描く。性質試験の命令数の上限に収めるため、図形ごとに別のゲストにする。 */
static void measured(int shape) {
    HDC dc;
    int w, b, kind, map, d;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    for (w = 0; w < 6; w++) {
        int width = widths[w];
        for (kind = 0; kind < 2; kind++) {
            for (b = 0; b < 4; b++) {
                for (map = 0; map < 4; map++) {
                    /* 整数倍でない写像の弧は、ペンに依らず測っていない。 */
                    if (map == 2 && shape >= 2) {
                        continue;
                    }
                    /* 太さ 9 を伸ばした写像は、下の二つの箱をペンより小さくする。 */
                    if (width == 9 && b >= 2 && (map == 1 || map == 2)) {
                        continue;
                    }
                    drawn(dc, shape, kind, width, boxes[b], map);
                }
            }
            /* ペンより小さい箱 (d < 0) は、形の規則が分かっていないので測定に入れない。 */
            for (d = 0; d <= 2; d++) {
                LONG small[3][4] = {{8, 8, 8 + width + d, 8 + width + d}, {8, 8, 8 + width + d, 38}, {8, 8, 38, 8 + width + d}};
                for (b = 0; b < 3; b++) {
                    drawn(dc, shape, kind, width, small[b], 0);
                }
            }
        }
    }
}
