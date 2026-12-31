/* 版 6 の SBARS_SIZEGRIP と見えない様式の状態の帯 (中身は guest/statusgrip.h)。 */
#include "statusgrip.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statusgrip6: start\r\n");
    run();
    put("statusgrip6: end\r\n");
    ExitProcess(42);
}
