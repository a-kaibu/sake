/*
 * 見える親の中の WebBrowser の部品 (guest/website.h) からフォーカスを他のコントロールへ移し、メッセージを取り出してから、子ウィンドウの
 * WM_DESTROY で部品を閉じて放す。体験版 206195984562 は「インストール」を押すと、記録の RichEdit へフォーカスを移し、最初の記録を
 * 書くときに説明の部品を閉じる。
 */
#include "website.h"

IMPORT HWND WINAPI SetFocus(HWND hwnd);

#define WS_VISIBLE 0x10000000u

void entry(void) {
    HWND other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("webaway: start\r\n");
    closing = TRUE;
    host();
    other = CreateWindowExA(0, "SakeWebParent", NULL, WS_CHILD | WS_VISIBLE, 10, 230, 100, 40, parent_window, NULL, GetModuleHandleA(NULL), NULL);
    line("show", (DWORD)ShowWindow(child_window, 5));
    line("show.parent", (DWORD)ShowWindow(parent_window, 5));
    pump(1500);
    windows("pumped");
    asking = FALSE;
    line("focus.moved", (DWORD)(SetFocus(other) != NULL));
    line("focus.other", (DWORD)(GetFocus() == other));
    pump(300);
    windows("away");
    line("destroyed", (DWORD)DestroyWindow(child_window));
    line("focus.kept", (DWORD)(GetFocus() == other));
    windows("destroyed");
    pump(300);
    DestroyWindow(parent_window);
    OleUninitialize();
    put("webaway: end\r\n");
    ExitProcess(42);
}
