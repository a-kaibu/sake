/* 題名の欄の無いウィンドウを活性にした後で、ダイアログを開いて題名の欄に触る (guest/dlgcap.h)。 */
#include "dlgcap.h"

IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);

/* 題名の欄の無い隠れたポップアップを活性にしてフォーカスを当てる。 */
static void focus(void) {
    HWND hwnd = popup(0x80000000u);
    SetFocus(hwnd);
    line("focus", (DWORD)(GetFocus() == hwnd));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    prepare();
    focus();
    dialog();
    caption();
    ExitProcess(42);
}
