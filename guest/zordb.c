/* 窓の並びの規則を探す測定。 */
#include "trialpop.h"
#include "zabove.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_popup();
    above(window, "open");
    SetWindowPos(window, HWND_NOTOPMOST, 124, 74, 816, 659, 0);
    above(window, "before");
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOW));
    above(window, "show");
    call("hide");
    done("hide", (DWORD)ShowWindow(window, SW_HIDE));
    above(window, "hide");
    pump();
    ExitProcess(42);
}
