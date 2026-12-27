/* 版 5.82 の ReBarWindow32 の描画 (中身は guest/rebarpaint.h)。 */
#include "rebarpaint.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rebarpaint: start\r\n");
    run();
    put("rebarpaint: end\r\n");
    ExitProcess(42);
}
