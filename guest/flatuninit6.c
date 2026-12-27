/* コモンコントロール版 6 (guest/flatuninit6.rc の manifest) の UninitializeFlatSB (中身は guest/flatuninit.h)。 */
#include "flatuninit.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("flatuninit6: start\r\n");
    run();
    put("flatuninit6: exit\r\n");
    ExitProcess(42);
}
