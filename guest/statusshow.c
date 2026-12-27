/* 版 5.82 の画面に出した状態の帯 (中身は guest/statusshow.h)。 */
#include "statusshow.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statusshow: start\r\n");
    run();
    put("statusshow: end\r\n");
    ExitProcess(42);
}
