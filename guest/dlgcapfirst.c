/* ダイアログを開いた後で、題名の欄に触る (guest/dlgcap.h)。 */
#include "dlgcap.h"

void entry(void) {
    prepare();
    dialog();
    caption();
    ExitProcess(42);
}
