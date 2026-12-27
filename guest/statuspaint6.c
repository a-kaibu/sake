/* コモンコントロール版 6 の msctls_statusbar32 の描画 (中身は guest/statuspaint.h)。 */
#include "statuspaint.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statuspaint6: start\r\n");
    run();
    put("statuspaint6: end\r\n");
    ExitProcess(42);
}
