/* ゲームの作った流れの JPEG の絵を源にする測定: 大きさの変換 (割合を変えない縮小)。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    scale_case(4);
    scale_case(5);
    ExitProcess(42);
}
