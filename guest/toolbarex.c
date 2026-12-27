/* コモンコントロール版 5.82 の CreateToolbarEx (中身は guest/toolbarex.h)。 */
#include "toolbarex.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolbarex: start\r\n");
    run();
    put("toolbarex: exit\r\n");
    ExitProcess(42);
}
