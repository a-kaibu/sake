/*
 * DrawEdge (対角線でない縁) の描く画素と、BF_ADJUST の書き戻す長方形と、戻り値。8x8 のビットマップの 1,1 を左上にした 6x6 の長方形に描き、
 * 画素を色の文字で書く。縁の 16 通り × 辺の 16 通り × 塗り方の 4 通り (普通・BF_SOFT・BF_FLAT・BF_MONO) × BF_MIDDLE の有無。
 */
#include "drawedge.h"

void entry(void) {
    static const UINT STYLES[] = {0, BF_SOFT, BF_FLAT, BF_MONO};
    HDC dc;
    HBRUSH ground;
    UINT edge, sides, style, middle;
    setup(&dc, &ground);
    for (edge = 0; edge < 16; edge++) {
        for (style = 0; style < 4; style++) {
            for (sides = 0; sides < 16; sides++) {
                for (middle = 0; middle < 2; middle++) {
                    one(dc, ground, edge, sides | STYLES[style] | (middle ? BF_MIDDLE : 0) | BF_ADJUST, SIDE - 2, SIDE - 2);
                }
            }
        }
    }
    ExitProcess(42);
}
