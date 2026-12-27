/* コモンコントロール版 5.82 の ComboBoxEx32 (中身は guest/comboex.h)。 */
#include "comboex.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("comboex: start\r\n");
    run();
    put("comboex: end\r\n");
    ExitProcess(42);
}
