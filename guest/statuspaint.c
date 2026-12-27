/* コモンコントロール版 5.82 の msctls_statusbar32 の描画 (中身は guest/statuspaint.h)。 */
#include "statuspaint.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statuspaint: start\r\n");
    run();
    put("statuspaint: end\r\n");
    ExitProcess(42);
}
