/*
 * DrawEdge の対角線の縁 (BF_DIAGONAL)。書き方は guest/drawedge.c と同じ。辺の指定は対角線の向きと塗る側を表す。
 */
#include "drawedge.h"

#define BF_DIAGONAL 0x0010u

void entry(void) {
    static const UINT STYLES[] = {0, BF_SOFT, BF_FLAT, BF_MONO};
    static const UINT EDGES[] = {1, 4, 5, 10};
    static const int SIZES[][2] = {{6, 3}, {3, 6}, {5, 5}, {2, 2}, {1, 1}, {0, 4}, {-1, 3}};
    HDC dc;
    HBRUSH ground;
    UINT edge, sides, style, middle;
    int e, size;
    setup(&dc, &ground);
    for (edge = 0; edge < 16; edge++) {
        for (style = 0; style < 4; style++) {
            for (sides = 0; sides < 16; sides++) {
                for (middle = 0; middle < 2; middle++) {
                    one(dc, ground, edge, BF_DIAGONAL | sides | STYLES[style] | (middle ? BF_MIDDLE : 0) | BF_ADJUST, SIDE - 2, SIDE - 2);
                }
            }
        }
    }
    for (size = 0; size < 7; size++) {
        for (e = 0; e < 4; e++) {
            for (sides = 0; sides < 16; sides++) {
                put_value("w", (DWORD)SIZES[size][0]);
                put_value(" h", (DWORD)SIZES[size][1]);
                put(" ");
                one(dc, ground, EDGES[e], BF_DIAGONAL | BF_MIDDLE | BF_ADJUST | sides, SIZES[size][0], SIZES[size][1]);
            }
        }
    }
    /* 幅と高さが 1 から 6 の全ての組 */
    for (size = 0; size < 36; size++) {
        for (sides = 0; sides < 16; sides++) {
            for (middle = 0; middle < 2; middle++) {
                put_value("w", (DWORD)(size / 6 + 1));
                put_value(" h", (DWORD)(size % 6 + 1));
                put(" ");
                one(dc, ground, 5, BF_DIAGONAL | BF_ADJUST | sides | (middle ? BF_MIDDLE : 0), size / 6 + 1, size % 6 + 1);
            }
        }
    }
    ExitProcess(42);
}
