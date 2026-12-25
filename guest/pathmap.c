/* 伸縮と世界の変換の下で記録したパスの点。行の書き方と写像の番号は pathmap.h。 */
#include "pathmap.h"

void entry(void) {
    HDC dc;
    LONG map, kind, turn;
    out = GetStdHandle((DWORD)-11);
    dc = canvas(32);
    seed = 31u;
    for (map = 0; map < 16; map++) {
        for (kind = 0; kind < 13; kind++) {
            for (turn = 0; turn < 5; turn++) {
                traced(dc, "map", map, kind, turn);
            }
        }
    }
    ExitProcess(42);
}
