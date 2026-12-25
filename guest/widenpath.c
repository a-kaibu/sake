/*
 * WidenPath の規則。
 *
 * 「名前=返り値 最後のエラー 点の数 点の並び」の点は 1/16 画素の単位で、前の字が型 (M は始まり、空白は線、C は閉じる線、
 * B は曲線)。測るときは 16 倍の写像で GetPath を呼ぶ。「名前#=値」は同じ形の結果をまとめた値。
 * 出力には、実行のたびに変わる値 (ハンドル、アドレス) を含めない。
 */
#include "widen.h"

static void maps(HDC dc) {
    static const LONG extents[][4] = {{2, 2, 1, 1}, {1, 1, 2, 2}, {3, 3, 2, 2}, {2, 5, 3, 3}, {16, 16, -1, 1}, {7, 7, 10, 10}};
    int i;
    for (i = 0; i < 12; i++) {
        const LONG *e = extents[i % 6];
        HGDIOBJ old = SelectObject(dc, geometric(0, 3));
        BeginPath(dc);
        figure(dc, 0);
        EndPath(dc);
        WidenPath(dc);
        SetMapMode(dc, 8);
        SetWindowExtEx(dc, e[0], e[1], NULL);
        SetViewportExtEx(dc, e[2], e[3], NULL);
        if (i >= 6) {
            SetWindowOrgEx(dc, 5, -3, NULL);
            SetViewportOrgEx(dc, 4, 9, NULL);
        }
        name("map", i, 0, 0);
        ch('=');
        list(GetPath(dc, points, types, 4096));
        SetWindowOrgEx(dc, 0, 0, NULL);
        SetViewportOrgEx(dc, 0, 0, NULL);
        SetMapMode(dc, 1);
        AbortPath(dc);
        DeleteObject(SelectObject(dc, old));
    }
}

void entry(void) {
    HDC dc;
    LONG w, c, j;
    HGDIOBJ old;
    static const LONG wide[] = {7, 8, 9, 10, 13, 16, 20, 33, 64, 101};
    static const float limits[] = {1.0f, 1.5f, 2.0f, 3.0f, 20.0f, 1000.0f};
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    SetLastError(7777);
    w = WidenPath(dc);
    num(w); ch(' '); num((LONG)GetLastError()); flush();
    SetLastError(7777);
    w = WidenPath(NULL);
    num(w); ch(' '); num((LONG)GetLastError()); flush();
    BeginPath(dc);
    SetLastError(7777);
    w = WidenPath(dc);
    num(w); ch(' '); num((LONG)GetLastError()); flush();
    AbortPath(dc);
    BeginPath(dc);
    widened(dc, "empty", 0, 0, 0);
    for (w = 1; w <= 6; w++) {
        for (c = 0; c < 3; c++) {
            for (j = 0; j < 3; j++) {
                with(dc, geometric((DWORD)(c << 8 | j << 12), (DWORD)w), "geometric", w, c, j, 0, FIGURES);
            }
        }
        with(dc, CreatePen(0, w, 0xFFFFFF), "solid", w, 0, 0, 0, FIGURES);
    }
    for (w = 0; w < 7; w++) {
        with(dc, CreatePen((int)w, 1, 0xFFFFFF), "style", w, 1, 0, 0, 3);
        with(dc, CreatePen((int)w, 4, 0xFFFFFF), "style", w, 4, 0, 0, 3);
        with(dc, cosmetic((DWORD)w), "cosmetic", w, 1, 0, 0, 3);
    }
    with(dc, geometric(5, 3), "null", 3, 0, 0, 0, 3);
    with(dc, geometric(6, 3), "inside", 3, 0, 0, 0, 3);
    for (w = 0; w < 10; w++) {
        for (c = 0; c < 3; c++) {
            with(dc, geometric((DWORD)(c << 8 | c << 12), (DWORD)wide[w]), "wide", wide[w], c, c, 0, 28);
        }
    }
    for (w = 0; w < 6; w++) {
        SetMiterLimit(dc, limits[w], NULL);
        with(dc, geometric(0x2200, 4), "limit", w, 4, 0, 0, FIGURES);
        with(dc, geometric(0x2200, 5), "limit", w, 5, 0, 0, FIGURES);
    }
    SetMiterLimit(dc, 10.0f, NULL);
    for (w = 0; w < 21; w++) {
        for (c = 0; c < 3; c++) {
            old = SelectObject(dc, geometric((DWORD)(c << 8 | c << 12), w < 14 ? 4 : 3));
            BeginPath(dc);
            special(dc, w);
            widened(dc, "special", w, c, 0);
            DeleteObject(SelectObject(dc, old));
        }
    }
    old = SelectObject(dc, geometric(0, 3));
    BeginPath(dc);
    figure(dc, 16);
    EndPath(dc);
    FlattenPath(dc);
    widened(dc, "flat", 0, 0, 0);
    DeleteObject(SelectObject(dc, old));
    maps(dc);
    ExitProcess(42);
}
