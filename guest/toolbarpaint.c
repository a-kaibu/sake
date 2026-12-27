/* コモンコントロール版 5.82 の ToolbarWindow32 の描画 (中身は guest/toolbarpaint.h)。 */
#include "toolbarpaint.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolbarpaint: start\r\n");
    run();
    put("toolbarpaint: end\r\n");
    ExitProcess(42);
}
