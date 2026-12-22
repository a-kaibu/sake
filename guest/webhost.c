/*
 * WebBrowser の部品 (ole32 の CoCreateInstance に渡す Shell.Explorer) を子ウィンドウへ埋め込む。体験版 206195984562
 * (WinRAR の自己解凍書庫) が説明の文を出すのと同じ順で呼ぶ (guest/website.h)。親は隠れたままにする。
 */
#include "website.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("webhost: start\r\n");
    host();
    windows("created");
    line("show", (DWORD)ShowWindow(child_window, 5));
    line("update", (DWORD)UpdateWindow(child_window));
    windows("child.shown");
    put("pump hidden\r\n");
    pump(1500);
    windows("pumped");
    line("destroyed", (DWORD)DestroyWindow(child_window));
    windows("destroyed");
    DestroyWindow(parent_window);
    OleUninitialize();
    put("webhost: end\r\n");
    ExitProcess(42);
}
