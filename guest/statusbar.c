/* コモンコントロール版 5.82 の状態の帯 (中身は guest/statusbar.h)。 */
#include "statusbar.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statusbar: start\r\n");
    run();
    put("statusbar: end\r\n");
    ExitProcess(42);
}
