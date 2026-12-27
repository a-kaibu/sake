/* コモンコントロール版 5.82 の ReBarWindow32 (中身は guest/rebar.h)。 */
#include "rebar.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rebar: start\r\n");
    run();
    put("rebar: end\r\n");
    ExitProcess(42);
}
