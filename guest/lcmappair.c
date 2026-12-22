/*
 * LCMapStringA (LCMAP_LOWERCASE) の後の最後のエラーと列の長さ (guest/lcmapsize.h): 二バイトの文字だけの列の、入れ物の形ごとと GetStringTypeA。
 */
#include "lcmapsize.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcmappair: start\r\n");
    fill();
    sweep("pairs.room", 0x0411u, pairs, 2, 0);
    sweep("pairs.count", 0x0411u, pairs, 2, 1);
    sweep("pairs.exact", 0x0411u, pairs, 2, 2);
    sweep("pairs.short", 0x0411u, pairs, 2, 3);
    sweep("pairs.types", 0x0411u, pairs, 2, 4);
    put("lcmappair: end\r\n");
    ExitProcess(42);
}
