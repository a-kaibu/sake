/*
 * ウィンドウでないハンドルへの DragAcceptFiles を問うゲスト。各呼び出しの前に最後のエラーを 0x1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT void WINAPI DragAcceptFiles(HWND window, BOOL accept);
IMPORT void WINAPI SetLastError(DWORD code);

static void ask(const char *label, HWND window, BOOL accept) {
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
    HWND window;
    int accept;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dragbad: start\r\n");
    {
        static WNDCLASSA window_class;
        window_class.proc = DefWindowProcA;
        window_class.class_name = "SakeDragBad";
        RegisterClassA(&window_class);
    }
    window = CreateWindowExA(0, "SakeDragBad", "", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    ask("first", window, 1);
    DestroyWindow(window);
    for (accept = 1; accept >= 0; accept--) {
        ask("destroyed", window, accept);
        ask("null", NULL, accept);
        ask("unused", (HWND)0x12345678, accept);
        ask("broadcast", (HWND)0xFFFF, accept);
        ask("message only", (HWND)(long)-3, accept);
    }
    put("dragbad: done\r\n");
    ExitProcess(42);
}
