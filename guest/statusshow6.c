/* コモンコントロール版 6 の画面に出した状態の帯 (中身は guest/statusshow.h)。 */
#include "statusshow.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("statusshow6: start\r\n");
    run();
    put("statusshow6: end\r\n");
    ExitProcess(42);
}
