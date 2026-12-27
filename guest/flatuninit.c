/* コモンコントロール版 5.82 の UninitializeFlatSB (中身は guest/flatuninit.h)。 */
#include "flatuninit.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flatuninit: start\r\n");
    run();
    put("flatuninit: exit\r\n");
    ExitProcess(42);
}
