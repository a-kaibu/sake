/*
 * SetWindowPos で活性にした隠れたポップアップ (guest/trialpop.h) を、もう一度 SetWindowPos で動かしてから見せる縦断シナリオ (user32)。
 * 活性にして初めて Z 順を渡す呼び出しだけが、IME のウィンドウを持ち主のすぐ前へ並べ直して Z 順を変える (WM_WINDOWPOSCHANGED に
 * SWP_NOZORDER が付かない。直に見せる形は guest/drawbar.c)。
 */
#include "trialpop.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("swpfirst: start\r\n");
    open_popup();
    call("first");
    done("first", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 124, 74, 816, 659, 0));
    call("second");
    done("second", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 104, 54, 816, 659, 0));
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOW));
    pump();
    put("swpfirst: end\r\n");
    ExitProcess(42);
}
