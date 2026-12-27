/* コモンコントロール版 5.82 の ToolbarWindow32 と CreateToolbarEx (中身は guest/toolbar.h)。 */
#include "toolbar.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolbar: start\r\n");
    run();
    put("toolbar: exit\r\n");
    ExitProcess(42);
}
