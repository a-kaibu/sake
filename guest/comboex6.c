/* コモンコントロール版 6 の ComboBoxEx32 (中身は guest/comboex.h)。 */
#include "comboex.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("comboex6: start\r\n");
    run();
    put("comboex6: end\r\n");
    ExitProcess(42);
}
