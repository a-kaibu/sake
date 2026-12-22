/*
 * msvcrt.dll の 16 ビットの単位の大文字と小文字の写しの、全ての単位の答え。low・up: towlower・towupper が変える単位と、足される値。
 */
#include "row.h"
#include "crt.h"

typedef unsigned short WCHAR;

IMPORT WCHAR towlower(WCHAR unit);
IMPORT WCHAR towupper(WCHAR unit);

#include "unitruns.h"

static void folds(const char *label, WCHAR (*fold)(WCHAR)) {
    DWORD unit;
    for (unit = 0; unit < 0x10000; unit++) {
        DWORD got = fold((WCHAR)unit);
        if (got != unit) {
            note(label, unit, (got - unit) & 0xFFFFu);
        }
    }
    close(label);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wcsfold: start\r\n");
    folds("low.", towlower);
    folds("up.", towupper);
    put("wcsfold: end\r\n");
    ExitProcess(42);
}
