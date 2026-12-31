/* 版 5.82 の SBARS_SIZEGRIP と見えない様式の状態の帯 (中身は guest/statusgrip.h)。 */
#include "statusgrip.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statusgrip: start\r\n");
    run();
    put("statusgrip: end\r\n");
    ExitProcess(42);
}
