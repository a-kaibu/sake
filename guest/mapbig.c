/*
 * 単精度に収まらない大きな座標を写す LPtoDP と DPtoLP と、パスへの記録。
 *
 * 「lp.写像.値.番号」「dp.写像.値.番号」は変換した点、「line.写像.値.番号」は MoveToEx と LineTo で記録した点を 1/16 画素で読んだもの。
 * 写像の番号は pathmap.h。番号は 0 がそのままの値、1 が符号を逆にした値。
 */
#include "pathmap.h"

IMPORT BOOL WINAPI LPtoDP(HDC dc, POINT *at, int count);
IMPORT BOOL WINAPI DPtoLP(HDC dc, POINT *at, int count);

static const LONG values[] = {
    16777217, 16777219, 33554435, 50331653, 67108871, 100663309, 134217721, 134217727, 134217735, 200000003,
    268435473, 536870951, 1000000007, 1073741840, 1073741888, 1073741889, 1500000001, 2147483100, 2147483647,
};

static const LONG picked[] = {0, 1, 2, 4, 5, 6, 8, 9, 10, 11, 13, 14, 15, 16};

static void place(HDC dc, LONG map) {
    if (map == 16) {
        SetMapMode(dc, 1);
    } else if (map < 8) {
        const LONG *m = stretches[map];
        SetMapMode(dc, 8);
        SetWindowExtEx(dc, m[0], m[1], NULL);
        SetViewportExtEx(dc, m[2], m[3], NULL);
        SetWindowOrgEx(dc, m[4], m[5], NULL);
        SetViewportOrgEx(dc, m[6], m[7], NULL);
    } else {
        SetGraphicsMode(dc, 2);
        SetWorldTransform(dc, worlds[map - 8]);
    }
}

static void told(const char *tag, LONG map, LONG value, LONG turn, BOOL ok, const POINT *at) {
    name(tag, map, value, turn);
    ch('=');
    num(ok);
    ch(' ');
    num(at->x);
    ch(',');
    num(at->y);
    flush();
}

void entry(void) {
    LONG i, k, turn;
    out = GetStdHandle((DWORD)-11);
    for (i = 0; i < (LONG)(sizeof(picked) / sizeof(picked[0])); i++) {
        LONG map = picked[i];
        for (k = 0; k < (LONG)(sizeof(values) / sizeof(values[0])); k++) {
            for (turn = 0; turn < 2; turn++) {
                HDC dc = canvas(32);
                POINT at;
                BOOL ok;
                LONG x = turn ? -values[k] : values[k];
                LONG y = (turn ? 7 : -7) - x / 2;
                place(dc, map);
                at.x = x;
                at.y = y;
                ok = LPtoDP(dc, &at, 1);
                told("lp", map, k, turn, ok, &at);
                at.x = x;
                at.y = y;
                ok = DPtoLP(dc, &at, 1);
                told("dp", map, k, turn, ok, &at);
                DeleteDC(dc);
                dc = canvas(32);
                place(dc, map);
                BeginPath(dc);
                MoveToEx(dc, x, y, NULL);
                ok = LineTo(dc, y, x);
                EndPath(dc);
                SetWorldTransform(dc, worlds[7]);
                SetGraphicsMode(dc, 1);
                SetWindowOrgEx(dc, 0, 0, NULL);
                SetViewportOrgEx(dc, 0, 0, NULL);
                name("line", map, k, turn);
                ch('=');
                num(ok);
                ch(' ');
                list(sixteenths(dc));
                DeleteDC(dc);
            }
        }
    }
    ExitProcess(42);
}
