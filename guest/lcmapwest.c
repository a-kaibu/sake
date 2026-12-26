/*
 * LCMapStringA (LCMAP_LOWERCASE) の後の最後のエラーと列の長さ (guest/lcmapsize.h): 一バイトの文字だけの列の、英語の地域。
 * 一つのゲストに全てを入れると、振る舞いの性質試験の 8 回が試験の時間の上限を超えるので、lcmapshort から分けた。
 */
#include "lcmapsize.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("lcmapwest: start\r\n");
    fill();
    sweep("western.room", 0x0409u, single, 1, 0);
    sweep("western.exact", 0x0409u, single, 1, 2);
    put("lcmapwest: end\r\n");
    ExitProcess(42);
}
