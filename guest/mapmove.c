/*
 * 平行移動だけの世界の変換の、画素に満たない移動の LPtoDP と DPtoLP。
 *
 * 「lp.変換.値.番号」「dp.変換.値.番号」は変換した点、「get.変換.値.番号」はその変換の下で記録した線を、同じ変換の GetPath で読んだ点。
 *番号は 0 が SetWorldTransform、1 が ModifyWorldTransform の MWT_RIGHTMULTIPLY で置いた変換、
 * 2 が 2 倍と 1/2 倍を続けて掛けて伸縮を 1 に戻した変換。
 */
#include "pathmap.h"

IMPORT BOOL WINAPI LPtoDP(HDC dc, POINT *at, int count);
IMPORT BOOL WINAPI DPtoLP(HDC dc, POINT *at, int count);
IMPORT BOOL WINAPI ModifyWorldTransform(HDC dc, const void *xform, DWORD how);

static const float moves[][2] = {
    {0.3f, 0.6f}, {-0.3f, -0.6f}, {0.5f, -0.5f}, {0.46875f, 0.53125f}, {-0.46875f, -0.53125f}, {1.5f, -1.5f}, {2.7f, -7.2f}, {100.96f, -100.04f}, {0.03f, 0.97f},
    {7.49f, -7.51f},
};

static const LONG values[] = {0, 1, -1, 7, -9, 1000, -1001, 16777217, -16777219, 134217735};

static void told(const char *tag, LONG move, LONG value, LONG turn, BOOL ok, const POINT *at) {
    name(tag, move, value, turn);
    ch('=');
    num(ok);
    ch(' ');
    num(at->x);
    ch(',');
    num(at->y);
    flush();
}

static void put_world(HDC dc, const float *move, LONG turn) {
    float world[6] = {1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f};
    SetWorldTransform(dc, world);
    if (turn == 2) {
        world[0] = 2.0f;
        world[3] = 2.0f;
        ModifyWorldTransform(dc, world, 3);
        world[0] = 0.5f;
        world[3] = 0.5f;
    }
    world[4] = move[0];
    world[5] = move[1];
    if (turn == 0) {
        SetWorldTransform(dc, world);
    } else {
        ModifyWorldTransform(dc, world, 3);
    }
}

void entry(void) {
    LONG i, k, turn;
    HDC dc;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    SetGraphicsMode(dc, 2);
    for (i = 0; i < (LONG)(sizeof(moves) / sizeof(moves[0])); i++) {
        for (k = 0; k < (LONG)(sizeof(values) / sizeof(values[0])); k++) {
            for (turn = 0; turn < 3; turn++) {
                POINT at;
                BOOL ok;
                put_world(dc, moves[i], turn);
                at.x = values[k];
                at.y = 3 - values[k];
                ok = LPtoDP(dc, &at, 1);
                told("lp", i, k, turn, ok, &at);
                put_world(dc, moves[i], turn);
                at.x = values[k];
                at.y = 3 - values[k];
                ok = DPtoLP(dc, &at, 1);
                told("dp", i, k, turn, ok, &at);
                BeginPath(dc);
                MoveToEx(dc, values[k], 3 - values[k], NULL);
                LineTo(dc, 3 - values[k], values[k]);
                EndPath(dc);
                GetPath(dc, points, types, 2);
                AbortPath(dc);
                told("get", i, k, turn, points[0].x == 3 - points[1].x, points);
            }
        }
    }
    ExitProcess(42);
}
