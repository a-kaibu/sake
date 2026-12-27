/* コモンコントロール版 6 の ReBarWindow32 (中身は guest/rebar.h)。 */
#include "rebar.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rebar6: start\r\n");
    run();
    put("rebar6: end\r\n");
    ExitProcess(42);
}
