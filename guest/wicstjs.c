/* ゲームの作った流れの JPEG の絵を源にする測定: 大きさの変換 (半分と端数)。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    scale_case(0);
    scale_case(1);
    ExitProcess(42);
}
