/*
 * LCMapStringA (LCMAP_LOWERCASE) の後の最後のエラーと列の長さ (guest/lcmapsize.h): 二バイトの文字だけの列の、足りない入れ物と GetStringTypeA。
 * 一つのゲストに全てを入れると、振る舞いの性質試験の 8 回が試験の時間の上限を超えるので、lcmappair から分けた。
 */
#include "lcmapsize.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcmappairshort: start\r\n");
    fill();
    sweep("pairs.short", 0x0411u, pairs, 2, 3);
    sweep("pairs.types", 0x0411u, pairs, 2, 4);
    put("lcmappairshort: end\r\n");
    ExitProcess(42);
}
