/* コモンコントロール版 5.82 の ToolbarWindow32 の描画 (中身は guest/toolbarshow.h)。 */
#include "toolbarshow.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolbarshow: start\r\n");
    toolbarshow_scenes();
    put("toolbarshow: end\r\n");
    ExitProcess(42);
}
