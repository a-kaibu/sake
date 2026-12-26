/* ゲームの作った流れの JPEG の絵を源にする測定: 大きさの変換の読みの失敗。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    scale_fail(0, 1);
    scale_fail(0, 2);
    scale_fail(0, 3);
    scale_fail(1, 2);
    ExitProcess(42);
}
