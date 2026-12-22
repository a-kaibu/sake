/*
 * LCMapStringA (LCMAP_LOWERCASE) の後の最後のエラーと列の長さ (guest/lcmapsize.h): 一バイトの文字だけの列の、足りない入れ物・GetStringTypeA と、英語の地域。
 */
#include "lcmapsize.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcmapshort: start\r\n");
    fill();
    sweep("single.short", 0x0411u, single, 1, 3);
    sweep("single.types", 0x0411u, single, 1, 4);
    sweep("western.room", 0x0409u, single, 1, 0);
    sweep("western.exact", 0x0409u, single, 1, 2);
    put("lcmapshort: end\r\n");
    ExitProcess(42);
}
