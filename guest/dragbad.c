/*
 * ウィンドウでないハンドルへの DragAcceptFiles を問うゲスト。各呼び出しの前に最後のエラーを 0x1234 にする。
 */
#include "out.h"

IMPORT void WINAPI DragAcceptFiles(HANDLE window, BOOL accept);
IMPORT HANDLE WINAPI CreateWindowExA(DWORD extended, LPCSTR name, LPCSTR title, DWORD style, int x, int y, int width, int height,
                                     HANDLE parent, HANDLE menu, HANDLE instance, void *parameter);
IMPORT BOOL WINAPI DestroyWindow(HANDLE window);
IMPORT void WINAPI SetLastError(DWORD code);

static void ask(const char *label, HANDLE window, BOOL accept) {
    DWORD error;
    SetLastError(0x1234);
    DragAcceptFiles(window, accept);
    error = GetLastError();
    put(label);
    put(accept ? " on" : " off");
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    HANDLE window;
    int accept;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dragbad: start\r\n");
    window = CreateWindowExA(0, "STATIC", "", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    ask("first", window, 1);
    DestroyWindow(window);
    for (accept = 1; accept >= 0; accept--) {
        ask("destroyed", window, accept);
        ask("null", NULL, accept);
        ask("unused", (HANDLE)0x12345678, accept);
        ask("broadcast", (HANDLE)0xFFFF, accept);
        ask("message only", (HANDLE)(long)-3, accept);
    }
    put("dragbad: done\r\n");
    ExitProcess(42);
}
