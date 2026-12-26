/* ゲームの作った流れの JPEG の絵を源にする測定: 向きの変換。 */
#include "wicstjs.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    turn_case(0);
    turn_case(1);
    turn_case(2);
    turn_case(3);
    ExitProcess(42);
}
