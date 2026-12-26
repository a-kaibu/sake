/* 重ねた源の測定の 前半 (`guest/wicstack.h`)。 */
#include "wicstack.h"

void entry(void) {
    stacked(0, 4);
    ExitProcess(42);
}
