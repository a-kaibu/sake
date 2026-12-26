/* ゲームの作った流れ (IStream) の JPEG の絵を源にする測定: 変換器の途中の読みの失敗。 */
#include "wicstjc.h"

void entry(void) {
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    for (k = 1; k <= 2; k++) {
        failing(0, k);
    }
    ExitProcess(42);
}
