/* コモンコントロール版 6 の状態の帯 (中身は guest/statusbar.h)。 */
#include "statusbar.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statusbar6: start\r\n");
    run();
    put("statusbar6: end\r\n");
    ExitProcess(42);
}
