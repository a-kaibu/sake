/*
 * プロセスで最初の SM_CXSIZE の準備 (重なるウィンドウの CreateWindowExA・AdjustWindowRect・GetSystemMetrics(SM_CXSIZE)
 * が共にし、最後のエラーを 0 にする) を、PeekMessageA・TranslateMessage・DispatchMessageA が済ませないかの縦断シナリオ (user32)。
 * guest/sdlwindow.c と同じに、ウィンドウを作る前に Shift を押して離し、メッセージを汲み出す。
 *
 * SendInput (VK_SHIFT の押しと離し) の後、最後のエラーを 1234 にしてメッセージの無くなるまで PeekMessageA (PM_REMOVE)・
 * TranslateMessage・DispatchMessageA を呼び、後の最後のエラーを書く。次に AdjustWindowRect
 * (準備がまだなら最後のエラーが 0 になる) と、NScripter の様式の重なるウィンドウを作り、各メッセージの最後のエラーを書く。
 */
#include "out.h"
#include "input.h"

IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD entered = GetLastError();
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put_value("  msg", msg < 0xC000u ? msg : 0xC000u);
    put_value(" entered", entered);
    put_value(" left", GetLastError());
    put("\r\n");
    return result;
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    RECT rect;
    INPUT inputs[2];
    DWORD i;
    DWORD count;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncepeek: start\r\n");
    module = GetModuleHandleA(NULL);
    for (i = 0; i < 2; i++) {
        inputs[i].type = INPUT_KEYBOARD;
        inputs[i].u.ki.vk = 0x10;
        inputs[i].u.ki.scan = 0;
        inputs[i].u.ki.flags = i == 0 ? 0 : KEYEVENTF_KEYUP;
        inputs[i].u.ki.time = 0;
        inputs[i].u.ki.extra = 0;
    }
    SendInput(2, inputs, sizeof(INPUT));
    SetLastError(MARK);
    count = 0;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        TranslateMessage(&msg);
        DispatchMessageA(&msg);
        count++;
    }
    put_value("pre.peek", count != 0xFFFFFFFFu);
    put_value(" error", GetLastError());
    put("\r\n");
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    put_value("pre.adjust", (DWORD)AdjustWindowRect(&rect, WS_NSCRIPTER, TRUE));
    put_value(" error", GetLastError());
    put("\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeOnce";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    SetLastError(MARK);
    window = CreateWindowExA(0, "SakeOnce", "once", WS_NSCRIPTER, 0, 0, 656, 539, NULL, NULL, module, NULL);
    put_value("window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("destroy", (DWORD)DestroyWindow(window));
    put_value(" error", GetLastError());
    put("\r\n");
    put("oncepeek: end\r\n");
    ExitProcess(42);
}
