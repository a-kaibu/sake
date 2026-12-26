/*
 * 破線の太いペンと ExtCreatePen の利用者の模様の規則。
 *
 * 「名前=返り値 最後のエラー 点の数 点の並び」は WidenPath の輪で、点は 1/16 画素の単位 (M は始まり、空白は線、C は閉じる線)。
 * 「名前#=値」は同じ形の結果をまとめた値、「名前*=値」は描いた絵の画素をまとめた値。
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "widen.h"

IMPORT int WINAPI GetObjectW(HGDIOBJ object, int length, void *out);
IMPORT BOOL WINAPI PolylineTo(HDC dc, const void *points, DWORD count);

/* 記録の途中のパスを終えて太らせ、点を `mixed` に足す。 */
static void mix_widened(HDC dc) {
    int i, n;
    EndPath(dc);
    mix(WidenPath(dc));
    n = sixteenths(dc);
    mix(n);
    for (i = 0; i < n; i++) {
        mix(types[i]);
        mix(points[i].x);
        mix(points[i].y);
    }
    AbortPath(dc);
}

static void trail(HDC dc, const LONG *spots, int count, int close) {
    int i;
    BeginPath(dc);
    MoveToEx(dc, spots[0], spots[1], NULL);
    for (i = 1; i < count; i++) {
        LineTo(dc, spots[2 * i], spots[2 * i + 1]);
    }
    if (close) {
        CloseFigure(dc);
    }
}

/* ペンを選んで `pen` を返し、前のペンは `drop` で戻る。 */
static void drop(HDC dc, HGDIOBJ old, HGDIOBJ pen) {
    SelectObject(dc, old);
    DeleteObject(pen);
}

static HGDIOBJ user(DWORD style, DWORD width, DWORD count, const DWORD *styles) {
    DWORD brush[3] = {0, 0x3060C0, 0};
    return ExtCreatePen(style | 7, width, brush, count, styles);
}

static const DWORD u1[] = {10}, u2[] = {10, 4}, u3[] = {7, 3, 2}, u4[] = {1, 1}, u5[] = {5, 2, 1, 2, 9, 4}, u6[] = {0, 5}, u7[] = {5, 0};
static const DWORD *const users[] = {u1, u2, u3, u4, u5, u6, u7};
static const DWORD counts[] = {1, 2, 3, 2, 6, 2, 2};
static const LONG widths[] = {1, 2, 3, 4, 5, 7, 10, 13};

/* 直線: 種類とキャップごとに、幅を続けてまとめる。幅 3 は点も書く。 */
static void lines(HDC dc) {
    static const LONG line[] = {10, 20, 90, 20};
    LONG s, w, c;
    for (s = 1; s <= 4; s++) {
        for (c = 0; c < 3; c++) {
            mixed = 2166136261u;
            for (w = 0; w < 8; w++) {
                HGDIOBJ pen = geometric((DWORD)(s | c << 8), (DWORD)widths[w]);
                HGDIOBJ old = SelectObject(dc, pen);
                trail(dc, line, 2, 0);
                mix_widened(dc);
                drop(dc, old, pen);
            }
            mixed_row("lines", s, c, 0, '#');
            {
                HGDIOBJ pen = geometric((DWORD)(s | c << 8), 3);
                HGDIOBJ old = SelectObject(dc, pen);
                trail(dc, line, 2, 0);
                widened(dc, "line", s, c, 0);
                drop(dc, old, pen);
            }
        }
    }
}

/* 向き: 斜めの線の長さの数え方。 */
static void directions(HDC dc) {
    static const LONG dirs[][2] = {{100, 0}, {0, 100}, {-100, 0}, {0, -100}, {100, 100}, {-100, 100}, {100, 50}, {50, 100}, {100, 33}, {97, 13}, {-71, -59}, {3, 100}, {60, 80}, {80, -60}};
    static const LONG some[] = {3, 4, 10};
    LONG d, w, s;
    for (d = 0; d < 14; d++) {
        LONG spots[4] = {200, 200, 0, 0};
        spots[2] = 200 + dirs[d][0];
        spots[3] = 200 + dirs[d][1];
        mixed = 2166136261u;
        for (w = 0; w < 3; w++) {
            for (s = 1; s <= 2; s++) {
                HGDIOBJ pen = geometric((DWORD)(s | 0x200), (DWORD)some[w]);
                HGDIOBJ old = SelectObject(dc, pen);
                trail(dc, spots, 2, 0);
                mix_widened(dc);
                drop(dc, old, pen);
            }
        }
        mixed_row("direction", d, 0, 0, '#');
    }
}

/* 角、閉じた図形、点灯の区間が角や終わりに丁度着く形。 */
static void corners(HDC dc) {
    static const LONG bent[] = {10, 10, 33, 10, 33, 31, 52, 31, 52, 33, 12, 60};
    static const LONG square[] = {10, 10, 40, 10, 40, 40, 10, 40};
    static const LONG shorty[] = {10, 10, 14, 10, 14, 13, 19, 13, 19, 20};
    static const LONG same[] = {9, 7, 9, 7};
    static const LONG stutter[] = {10, 10, 20, 10, 20, 10, 40, 10};
    static const LONG back[] = {10, 10, 30, 10, 10, 10};
    static const LONG tri[] = {10, 10, 15, 10, 12, 14};
    LONG c, j, i;
    for (c = 0; c < 3; c++) {
        for (j = 0; j < 3; j++) {
            HGDIOBJ pen = geometric((DWORD)(1 | c << 8 | j << 12), 5);
            HGDIOBJ old = SelectObject(dc, pen);
            mixed = 2166136261u;
            trail(dc, bent, 6, 0);
            mix_widened(dc);
            trail(dc, square, 4, 1);
            mix_widened(dc);
            drop(dc, old, pen);
            pen = geometric((DWORD)(2 | c << 8 | j << 12), 6);
            old = SelectObject(dc, pen);
            trail(dc, shorty, 5, 0);
            mix_widened(dc);
            drop(dc, old, pen);
            mixed_row("corner", c, j, 0, '#');
        }
    }
    for (i = 0; i < 24; i++) {
        LONG box[8] = {10, 10, 0, 10, 0, 20, 10, 20};
        HGDIOBJ pen = geometric(1 | 0x200, 4);
        HGDIOBJ old = SelectObject(dc, pen);
        box[2] = box[4] = 14 + i;
        mixed = 2166136261u;
        trail(dc, box, 4, 1);
        mix_widened(dc);
        drop(dc, old, pen);
        pen = geometric(2 | 0x2000, 3);
        old = SelectObject(dc, pen);
        trail(dc, box, 4, 1);
        mix_widened(dc);
        drop(dc, old, pen);
        mixed_row("around", i, 0, 0, '#');
    }
    for (i = 8; i < 20; i++) {
        LONG bend[6] = {10, 10, 0, 10, 0, 40};
        HGDIOBJ pen = geometric(1 | 0x200, 4);
        HGDIOBJ old = SelectObject(dc, pen);
        bend[2] = bend[4] = 10 + i;
        mixed = 2166136261u;
        trail(dc, bend, 3, 0);
        mix_widened(dc);
        drop(dc, old, pen);
        pen = geometric(1 | 0x100, 4);
        old = SelectObject(dc, pen);
        trail(dc, bend, 3, 0);
        mix_widened(dc);
        drop(dc, old, pen);
        mixed_row("atbend", i, 0, 0, '#');
    }
    for (i = 0; i < 3; i++) {
        HGDIOBJ pen = geometric((DWORD)(1 | i << 8), 4);
        HGDIOBJ old = SelectObject(dc, pen);
        trail(dc, same, 2, 0);
        widened(dc, "same", i, 0, 0);
        trail(dc, stutter, 4, 0);
        widened(dc, "stutter", i, 0, 0);
        trail(dc, back, 3, 0);
        widened(dc, "back", i, 0, 0);
        drop(dc, old, pen);
        pen = geometric((DWORD)(1 | i << 8), 8);
        old = SelectObject(dc, pen);
        trail(dc, tri, 3, 1);
        widened(dc, "whole", i, 0, 0);
        drop(dc, old, pen);
    }
}

/* 曲線と二つの輪郭。 */
static void curves(HDC dc) {
    static const LONG curve[] = {10, 90, 40, -20, 90, 160, 130, 40};
    static const LONG two[] = {10, 10, 27, 10, 10, 30, 50, 30};
    LONG s, w;
    for (s = 1; s <= 4; s++) {
        HGDIOBJ pen = geometric((DWORD)(s | 0x200), 4);
        HGDIOBJ old = SelectObject(dc, pen);
        mixed = 2166136261u;
        BeginPath(dc);
        MoveToEx(dc, two[0], two[1], NULL);
        LineTo(dc, two[2], two[3]);
        MoveToEx(dc, two[4], two[5], NULL);
        LineTo(dc, two[6], two[7]);
        mix_widened(dc);
        BeginPath(dc);
        Ellipse(dc, 10, 10, 60, 45);
        mix_widened(dc);
        BeginPath(dc);
        Ellipse(dc, 10, 10, 60, 45);
        FlattenPath(dc);
        mix_widened(dc);
        BeginPath(dc);
        special(dc, 2);
        mix_widened(dc);
        BeginPath(dc);
        Rectangle(dc, 10, 10, 41, 33);
        mix_widened(dc);
        mixed_row("path", s, 0, 0, '#');
        drop(dc, old, pen);
    }
    for (w = 1; w <= 4; w++) {
        HGDIOBJ pen = geometric(1 | 0x200 | 0x1000, (DWORD)w);
        HGDIOBJ old = SelectObject(dc, pen);
        mixed = 2166136261u;
        BeginPath(dc);
        PolyBezier(dc, curve, 4);
        mix_widened(dc);
        mixed_row("curve", w, 0, 0, '#');
        drop(dc, old, pen);
    }
    {
        HGDIOBJ pen = geometric(1 | 0x200, 3);
        HGDIOBJ old = SelectObject(dc, pen);
        BeginPath(dc);
        PolyBezier(dc, curve, 4);
        widened(dc, "bezier", 0, 0, 0);
        drop(dc, old, pen);
    }
}

/* 利用者の模様。 */
static void user_styles(HDC dc) {
    static const LONG line[] = {10, 20, 90, 20};
    static const LONG slope[] = {10, 10, 70, 55};
    static const LONG some[] = {1, 3, 6};
    LONG s, w;
    for (s = 0; s < 7; s++) {
        mixed = 2166136261u;
        for (w = 0; w < 3; w++) {
            HGDIOBJ pen = user(0x10200, (DWORD)some[w], counts[s], users[s]);
            HGDIOBJ old = SelectObject(dc, pen);
            trail(dc, line, 2, 0);
            mix_widened(dc);
            drop(dc, old, pen);
            pen = user(0x10000, (DWORD)some[w], counts[s], users[s]);
            old = SelectObject(dc, pen);
            trail(dc, slope, 2, 0);
            mix_widened(dc);
            drop(dc, old, pen);
        }
        mixed_row("user", s, 0, 0, '#');
    }
}

static void made(const char *tag, LONG a, DWORD style, DWORD width, DWORD count, const DWORD *styles) {
    DWORD brush[3] = {0, 0x3060C0, 0};
    DWORD got[32];
    HGDIOBJ pen;
    int n, i;
    SetLastError(7777);
    pen = ExtCreatePen(style, width, brush, count, styles);
    name(tag, a, (LONG)width, 0);
    ch('=');
    num(pen != NULL);
    ch(' ');
    num((LONG)GetLastError());
    if (pen) {
        n = GetObjectW(pen, sizeof got, got);
        ch(' ');
        num(n);
        for (i = 0; i < n / 4; i++) {
            ch(' ');
            num((LONG)got[i]);
        }
        ch(' ');
        num(GetObjectW(pen, 24, got));
        ch(' ');
        num(GetObjectW(pen, 16, got));
        ch(' ');
        num(GetObjectW(pen, 0, NULL));
        DeleteObject(pen);
    }
    flush();
}

/* 作るときの受け付けと GetObject。 */
static void creation(void) {
    static const DWORD zeros[] = {0, 0}, minus[] = {0xFFFFFFFFu}, gaps[] = {3, 0, 0, 2}, pair[] = {2, 1}, big[] = {17, 2};
    static DWORD many[20];
    LONG s, i;
    for (i = 0; i < 20; i++) {
        many[i] = 2;
    }
    made("made", 0, 0x10007, 3, 0, NULL);
    made("made", 1, 0x10007, 3, 0, u1);
    made("made", 2, 0x10007, 3, 1, NULL);
    made("made", 3, 0x10007, 3, 16, many);
    made("made", 4, 0x10007, 3, 17, many);
    made("made", 5, 0x10007, 3, 2, zeros);
    made("made", 6, 0x10007, 3, 1, minus);
    made("made", 7, 0x10007, 3, 4, gaps);
    made("made", 8, 0x10001, 3, 1, u1);
    made("made", 9, 0x10001, 3, 0, u1);
    made("made", 10, 7, 1, 2, u6);
    made("made", 11, 7, 1, 2, u7);
    made("made", 12, 0x10007, 3, 1, big);
    made("made", 13, 7, 1, 1, u1);
    made("made", 14, 5, 5, 0, NULL);
    made("made", 15, 0x10005, 5, 0, NULL);
    for (s = 0; s < 10; s++) {
        made("flat", s, 0x10000 | (DWORD)s, 0, s == 7 ? 1u : 0u, s == 7 ? pair : NULL);
        made("one", s, 0x10000 | (DWORD)s, 1, s == 7 ? 1u : 0u, s == 7 ? pair : NULL);
        made("cosmetic", s, (DWORD)s, 0, s == 7 ? 1u : 0u, s == 7 ? pair : NULL);
        made("thin", s, (DWORD)s, 1, s == 7 ? 2u : 0u, s == 7 ? pair : NULL);
    }
}

static void picture_row(const char *tag, LONG a, LONG b, LONG y) {
    int x;
    GdiFlush();
    name(tag, a, b, y);
    ch('=');
    for (x = 0; x < 48; x++) {
        ch((pixels[y * 48 + x] & 0xFFFFFFu) != 0xFFFFFFu ? '1' : '0');
    }
    flush();
}

/* 直に引く: 太いペンは描画ごとに位相を数え直し、化粧の利用者の模様は続く LineTo に持ち越す。 */
static void direct(HDC dc) {
    static const LONG tail[] = {30, 24, 46, 24};
    static const DWORD c1[] = {1}, c2[] = {2, 1}, c3[] = {1, 2, 3}, c4[] = {4, 1, 1, 1, 2, 3}, c5[] = {17, 2};
    static const DWORD *const cosmetics[] = {c1, c2, c3, c4, c5};
    static const DWORD sizes[] = {1, 2, 3, 6, 2};
    LONG s, w, i;
    for (s = 1; s <= 4; s++) {
        HGDIOBJ pen = geometric((DWORD)(s | 0x200), 3);
        HGDIOBJ old = SelectObject(dc, pen);
        clean(dc);
        MoveToEx(dc, 0, 8, NULL);
        LineTo(dc, 46, 8);
        MoveToEx(dc, 0, 24, NULL);
        LineTo(dc, 13, 24);
        LineTo(dc, 26, 24);
        PolylineTo(dc, tail, 2);
        BeginPath(dc);
        MoveToEx(dc, 0, 40, NULL);
        LineTo(dc, 46, 40);
        EndPath(dc);
        StrokePath(dc);
        picture_row("joined", s, 0, 8);
        picture_row("joined", s, 0, 24);
        picture_row("joined", s, 0, 40);
        drop(dc, old, pen);
    }
    for (s = 1; s <= 4; s++) {
        for (w = 0; w < 11; w++) {
            HGDIOBJ pen = geometric((DWORD)(s | (w % 3) << 8 | (w % 3) << 12), 3 + (DWORD)(w % 4));
            HGDIOBJ old = SelectObject(dc, pen);
            clean(dc);
            shape(dc, w);
            picture("shape", s, w, 0);
            SelectObject(dc, GetStockObject(0));
            SetROP2(dc, 7);
            clean(dc);
            shape(dc, w);
            picture("xor", s, w, 0);
            SetROP2(dc, 13);
            SelectObject(dc, GetStockObject(5));
            drop(dc, old, pen);
        }
    }
    for (s = 0; s < 5; s++) {
        HGDIOBJ pen = user(0, 1, sizes[s], cosmetics[s]);
        HGDIOBJ old = SelectObject(dc, pen);
        clean(dc);
        MoveToEx(dc, 0, 1, NULL);
        LineTo(dc, 48, 1);
        MoveToEx(dc, 47, 3, NULL);
        LineTo(dc, -1, 3);
        MoveToEx(dc, 0, 5, NULL);
        for (i = 5; i < 48; i += 5) {
            LineTo(dc, i, 5);
        }
        MoveToEx(dc, 0, 7, NULL);
        LineTo(dc, 48, 16);
        MoveToEx(dc, 2, 18, NULL);
        LineTo(dc, 20, 18);
        LineTo(dc, 20, 30);
        LineTo(dc, 44, 30);
        Rectangle(dc, 2, 33, 30, 44);
        Ellipse(dc, 32, 33, 47, 47);
        picture_row("cosmetic", s, 0, 1);
        picture_row("cosmetic", s, 0, 3);
        picture_row("cosmetic", s, 0, 5);
        picture("cosmetics", s, 0, 0);
        drop(dc, old, pen);
    }
}

void entry(void) {
    HDC dc;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    lines(dc);
    directions(dc);
    corners(dc);
    curves(dc);
    user_styles(dc);
    creation();
    direct(dc);
    ExitProcess(42);
}
