/* コモンコントロール版 6 の CreateToolbarEx (中身は guest/toolbarex.h)。 */
#include "toolbarex.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolbarex6: start\r\n");
    run();
    put("toolbarex6: exit\r\n");
    ExitProcess(42);
}
