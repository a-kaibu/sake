/*
 * LCMapStringA (LCMAP_LOWERCASE) の後の最後のエラーと列の長さ (guest/lcmapsize.h): 一バイトの文字だけの列の、足りる入れ物・数だけを問う形・ちょうどの入れ物。
 */
#include "lcmapsize.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcmapsize: start\r\n");
    fill();
    sweep("single.room", 0x0411u, single, 1, 0);
    sweep("single.count", 0x0411u, single, 1, 1);
    sweep("single.exact", 0x0411u, single, 1, 2);
    put("lcmapsize: end\r\n");
    ExitProcess(42);
}
