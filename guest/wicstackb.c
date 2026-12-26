/* 重ねた源の測定の 後半 (`guest/wicstack.h`)。 */
#include "wicstack.h"

void entry(void) {
    stacked(4, 7);
    ExitProcess(42);
}
