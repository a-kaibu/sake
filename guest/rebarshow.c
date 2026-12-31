/* コモンコントロール版 5.82 の画面に出した ReBarWindow32 の絵 (中身は guest/rebarshow.h)。 */
#include "rebarshow.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rebarshow: start\r\n");
    arranged_all();
    put("rebarshow: end\r\n");
    ExitProcess(42);
}
