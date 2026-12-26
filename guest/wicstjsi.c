/* ゲームの作った流れの JPEG の絵を源にする測定: 割合を変えて写す。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    mixed();
    ExitProcess(42);
}
