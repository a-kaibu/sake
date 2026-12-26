/*
 * LCMapStringA (LCMAP_LOWERCASE) の後の最後のエラーと列の長さ (guest/lcmapsize.h): 二バイトの文字だけの列の、足りる入れ物・数だけを問う形・ちょうどの入れ物 (残りは lcmappairshort)。
 */
#include "lcmapsize.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcmappair: start\r\n");
    fill();
    sweep("pairs.room", 0x0411u, pairs, 2, 0);
    sweep("pairs.count", 0x0411u, pairs, 2, 1);
    sweep("pairs.exact", 0x0411u, pairs, 2, 2);
    put("lcmappair: end\r\n");
    ExitProcess(42);
}
