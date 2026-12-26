/* ゲームの作った流れ (IStream) の JPEG の絵を源にする測定: 変換器の途中の読みの失敗。 */
#include "wicstjc.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wic = factory();
    failing(0, 3);
    ExitProcess(42);
}
