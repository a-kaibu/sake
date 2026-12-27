/* コモンコントロール版 6 の ToolbarWindow32 と CreateToolbarEx (中身は guest/toolbar.h)。 */
#include "toolbar.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolbar6: start\r\n");
    run();
    put("toolbar6: exit\r\n");
    ExitProcess(42);
}
