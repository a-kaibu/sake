/* コモンコントロール版 6 の画面に出した ReBarWindow32 の絵 (中身は guest/rebarshow.h)。 */
#include "rebarshow.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("rebarshow6: start\r\n");
    arranged_all();
    put("rebarshow6: end\r\n");
    ExitProcess(42);
}
