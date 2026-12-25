/*
 * WebBrowser の部品を埋め込んだまま (guest/website.h)、隠れた親を動かし、部品を閉じずにプロセスを終える縦断シナリオ。sake は部品の
 * 新しい場所をランタイムの側へ知らせ、プロセスの終わりに閉じる (crates/sake/tests/webpage.rs)。
 */
#include "website.h"

IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("webleft: start\r\n");
    host();
    line("show", (DWORD)ShowWindow(child_window, 5));
    line("moved", (DWORD)MoveWindow(parent_window, 110, 90, 520, 340, 0));
    windows("moved");
    put("webleft: end\r\n");
    ExitProcess(42);
}
