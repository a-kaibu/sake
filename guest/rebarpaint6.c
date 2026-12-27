/* コモンコントロール版 6 の ReBarWindow32 の描画 (中身は guest/rebarpaint.h)。 */
#include "rebarpaint.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rebarpaint6: start\r\n");
    run();
    put("rebarpaint6: end\r\n");
    ExitProcess(42);
}
