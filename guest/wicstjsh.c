/* ゲームの作った流れの JPEG の絵を源にする測定: 向きの変換の読みの失敗。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    turn_fail(1, 2);
    turn_fail(2, 1);
    turn_fail(8, 3);
    ExitProcess(42);
}
