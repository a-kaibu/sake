/* ゲームの作った流れの JPEG の絵を源にする測定: 大きさの変換 (拡大と割合を変えない縮小)。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    scale_case(2);
    scale_case(3);
    ExitProcess(42);
}
