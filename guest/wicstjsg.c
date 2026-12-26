/* ゲームの作った流れの JPEG の絵を源にする測定: 向きの変換 (左右の反転と上下の反転)。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    turn_case(8);
    turn_case(9);
    turn_case(16);
    turn_case(17);
    ExitProcess(42);
}
