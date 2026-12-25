/* 題名の欄に触った後で、ダイアログを二度開く (guest/dlgcap.h)。 */
#include "dlgcap.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    prepare();
    caption();
    dialog();
    dialog();
    ExitProcess(42);
}
