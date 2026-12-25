/*
 * 伸縮と世界の変換の下で記録したパスの点。
 *
 * 「写像.図形.番号=返り値 点の数 点の並び」。点は 1/16 画素の単位で、書き方は widenpath.c と同じ。
 * 「bare」は PS_NULL のペンを選んだときの図形。写像の 0〜7 は GM_COMPATIBLE の MM_ANISOTROPIC、8〜15 は GM_ADVANCED の世界の変換。
 */
#include "widen.h"

IMPORT int WINAPI SetGraphicsMode(HDC dc, int mode);
IMPORT BOOL WINAPI SetWorldTransform(HDC dc, const void *xform);
IMPORT BOOL WINAPI PolylineTo(HDC dc, const void *points, DWORD count);
IMPORT BOOL WINAPI AngleArc(HDC dc, int x, int y, DWORD radius, float start, float sweep);
IMPORT BOOL WINAPI Chord(HDC dc, int left, int top, int right, int bottom, int sx, int sy, int ex, int ey);

/* ウィンドウの幅、ビューポートの幅、ウィンドウの原点、ビューポートの原点。 */
static const LONG stretches[][8] = {
    {3, 3, 2, 2, 0, 0, 0, 0}, {2, 5, 3, 3, 0, 0, 0, 0}, {16, 16, 1, 1, 0, 0, 0, 0}, {16, 16, -1, 1, 0, 0, 0, 0},
    {7, 7, 10, 10, 5, -3, 4, 9}, {1, 1, -2, 3, 0, 0, 40, 0}, {10, 7, 33, -100, -4, 11, 0, 300}, {1, 1, 1, 1, 7, -8, 2, 5},
};

/* 世界の変換。 */
static const float worlds[][6] = {
    {1.5f, 0.0f, 0.0f, 0.5f, 0.0f, 0.0f}, {0.0f, 1.0f, -1.0f, 0.0f, 60.0f, 0.0f}, {0.8660254f, 0.5f, -0.5f, 0.8660254f, 20.25f, 3.5f},
    {1.0f, 0.0f, 0.5f, 1.0f, 0.0f, 0.0f}, {-1.0f, 0.0f, 0.0f, 1.0f, 70.0f, 0.0f}, {1.0f, 0.0f, 0.0f, 1.0f, 0.3f, 0.6f},
    {2.7f, 0.3f, -0.4f, 1.9f, 0.0f, 0.0f}, {1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f},
};

static BOOL recorded(HDC dc, LONG kind) {
    LONG s[8];
    LONG i;
    BOOL ok;
    for (i = 0; i < 8; i++) {
        s[i] = next(60);
    }
    if (kind == 0) {
        MoveToEx(dc, s[0], s[1], NULL);
        LineTo(dc, s[2], s[3]);
        ok = LineTo(dc, s[4], s[5]);
    } else if (kind == 1) {
        ok = Polyline(dc, s, 4);
    } else if (kind == 2) {
        MoveToEx(dc, s[0], s[1], NULL);
        ok = PolylineTo(dc, s + 2, 3);
    } else if (kind == 3) {
        ok = PolyBezier(dc, s, 4);
    } else if (kind == 4) {
        ok = Polygon(dc, s, 4);
    } else if (kind == 5) {
        ok = Rectangle(dc, s[0], s[1], s[2], s[3]);
    } else if (kind == 6) {
        ok = Ellipse(dc, s[0], s[1], s[2], s[3]);
    } else if (kind == 7) {
        ok = RoundRect(dc, s[0], s[1], s[2], s[3], s[4] / 4, s[5] / 4);
    } else if (kind == 8) {
        ok = Arc(dc, s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]);
    } else if (kind == 9) {
        MoveToEx(dc, s[1], s[0], NULL);
        ArcTo(dc, s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]);
        ok = LineTo(dc, s[3], s[2]);
    } else if (kind == 10) {
        ok = Chord(dc, s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]);
    } else if (kind == 11) {
        ok = Pie(dc, s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]);
    } else {
        MoveToEx(dc, s[0], s[1], NULL);
        ok = AngleArc(dc, s[2], s[3], (DWORD)s[4] + 1u, (float)(s[5] * 6), (float)(s[6] * 12 - 360));
    }
    return ok;
}

static void traced(HDC dc, const char *tag, LONG map, LONG kind, LONG turn) {
    BOOL ok;
    if (map < 8) {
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
    SetArcDirection(dc, 1 + turn % 2);
    BeginPath(dc);
    ok = recorded(dc, kind);
    EndPath(dc);
    SetWorldTransform(dc, worlds[7]);
    SetGraphicsMode(dc, 1);
    SetWindowOrgEx(dc, 0, 0, NULL);
    SetViewportOrgEx(dc, 0, 0, NULL);
    name(tag, map, kind, turn);
    ch('=');
    num(ok);
    ch(' ');
    list(sixteenths(dc));
    AbortPath(dc);
}

void entry(void) {
    HDC dc;
    LONG map, kind, turn;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    seed = 31u;
    for (map = 0; map < 16; map++) {
        for (kind = 0; kind < 13; kind++) {
            for (turn = 0; turn < 5; turn++) {
                traced(dc, "map", map, kind, turn);
            }
        }
    }
    SelectObject(dc, GetStockObject(8));
    for (map = 0; map < 16; map++) {
        for (kind = 5; kind < 13; kind++) {
            for (turn = 0; turn < 2; turn++) {
                traced(dc, "bare", map, kind, turn);
            }
        }
    }
    ExitProcess(42);
}
