/* ゲームの作った流れの JPEG の絵を源にする測定: 大きさの変換 (横だけの拡大と面積の平均)。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    scale_case(6);
    scale_case(7);
    ExitProcess(42);
}
