/*
 * WebBrowser の部品 (guest/website.h) を、子ウィンドウの WM_DESTROY で閉じて放す。体験版 206195984562 は説明の文を差し替えるたびに、
 * 読み込みの知らせを取り出す前の部品を閉じて次を作り、最後の部品はメッセージを取り出してから閉じる。
 */
#include "website.h"

static void leave(void) {
    line("show", (DWORD)ShowWindow(child_window, 5));
    line("destroyed", (DWORD)DestroyWindow(child_window));
    windows("destroyed");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("webclose: start\r\n");
    closing = TRUE;
    host();
    leave();
    put("pump between\r\n");
    pump(300);
    place();
    pump(1500);
    windows("pumped");
    leave();
    put("pump after\r\n");
    pump(300);
    DestroyWindow(parent_window);
    OleUninitialize();
    put("webclose: end\r\n");
    ExitProcess(42);
}
