/*
 * 全画面のポップアップにした隠れたウィンドウ (guest/fullpop.h) の、溜まったメッセージを取り出してから見せる縦断シナリオ (user32)。
 * 題名の欄を除いたときに届く WM_DWMNCRENDERINGCHANGED (0) を、隠れたまま送る。
 */
#include "fullpop.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fullpop: start\r\n");
    go_full();
    pump();
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOW));
    call("update");
    done("update", (DWORD)UpdateWindow(window));
    call("focus");
    done("focus", (DWORD)(SetFocus(window) == window));
    pump();
    put("fullpop: end\r\n");
    ExitProcess(42);
}
