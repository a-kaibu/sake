/*
 * DrawEdge の、幅と高さが -1 から 3 の長方形と、BF_ADJUST の無い旗。書き方は guest/drawedge.c と同じ。
 */
#include "drawedge.h"

void entry(void) {
    HDC dc;
    HBRUSH ground;
    setup(&dc, &ground);
    /* 狭いか裏返しの長方形 */
    {
        static const UINT EDGES[] = {5, 6, 9, 10};
        static const UINT SIDES[] = {1, 2, 4, 8, 3, 12, 15};
        int width, height, e, side;
        for (width = -1; width < 4; width++) {
            for (height = -1; height < 4; height++) {
                for (e = 0; e < 4; e++) {
                    for (side = 0; side < 7; side++) {
                        put_value("w", (DWORD)width);
                        put_value(" h", (DWORD)height);
                        put(" ");
                        one(dc, ground, EDGES[e], SIDES[side] | BF_MIDDLE | BF_ADJUST, width, height);
                    }
                }
            }
        }
    }
    /* BF_ADJUST の無いとき */
    {
        static const UINT EDGES[] = {0, 1, 5, 9, 15};
        static const UINT FLAGS[] = {0x3, 0xF, 0x800, 0x80F, 0x400F, 0x800F};
        int e, f;
        for (e = 0; e < 5; e++) {
            for (f = 0; f < 6; f++) {
                put("kept ");
                one(dc, ground, EDGES[e], FLAGS[f], SIDE - 2, SIDE - 2);
            }
        }
    }
    ExitProcess(42);
}
