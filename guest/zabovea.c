/* DrawMenuBar の前に、窓の上に何があるかを書く測定。 */
#define NO_EDIT
#define SHOWLOG_REGIONS
#include "zabove.h"

IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("drawbar: start\r\n");
    open_popup();
#ifndef NO_BAR
    call("hidden");
    done("hidden", (DWORD)DrawMenuBar(window));
    above("hidden");
#endif
#ifndef NO_HIDE
    call("hide");
    done("hide", (DWORD)ShowWindow(window, SW_HIDE));
    above("hide");
#endif
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOW));
    above("show");
    pump();
    ExitProcess(42);
}
