/* コモンコントロール版 6 の ToolbarWindow32 の描画 (中身は guest/toolbarpaint.h)。 */
#include "toolbarpaint.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolbarpaint6: start\r\n");
    run();
    put("toolbarpaint6: end\r\n");
    ExitProcess(42);
}
