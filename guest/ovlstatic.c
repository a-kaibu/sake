/*
 * システムのクラス STATIC の重なるウィンドウを作ってすぐに手続きを差し替える縦断シナリオ (user32 の CreateWindowExA・
 * SetWindowLongA (GWL_WNDPROC)・CallWindowProcA)。体験版 c02c (Inno Setup の起動の部分) は、題名 "InnoSetupLdrWindow"・
 * 様式 0・拡張の様式 0・(0, 0, 0, 0) の隠れた STATIC を作り、手続きを自分のものに替えて、WM_QUERYENDSESSION と 0x496 の他を
 * 前の手続きへ CallWindowProcA で渡す。作った後の最後のエラー・様式・長方形・題名・クラスの名前、差し替えの前の手続きが
 * 0 でないか、送った 0x496 と、壊すときに届くメッセージ (前の手続きの答えと、その後の最後のエラーも) を書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int size);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *text, int size);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define GWL_WNDPROC (-4)
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define MARK 1234u
#define LAUNCHER_MESSAGE 0x0496u
#define WM_QUERYENDSESSION 0x0011u
#define WM_GETOBJECT 0x003Du

static WNDPROC previous;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (msg == WM_GETOBJECT) {
        return CallWindowProcA(previous, hwnd, msg, wparam, lparam);
    }
    put("proc");
    put_value(" msg", msg);
    put_value(" error", GetLastError());
    put_value(" wparam", wparam);
    put_value(" lparam", (DWORD)lparam);
    if (msg == LAUNCHER_MESSAGE || msg == WM_QUERYENDSESSION) {
        put(" kept\r\n");
        return 0;
    }
    SetLastError(MARK);
    result = CallWindowProcA(previous, hwnd, msg, wparam, lparam);
    put_value(" result", (DWORD)result);
    put_value(" after", GetLastError());
    put("\r\n");
    return result;
}

void entry(void) {
    HINSTANCE module;
    HWND window;
    RECT got;
    MSG msg;
    char text[64];
    int n;
    int count;
    LRESULT sent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ovlstatic: start\r\n");
    module = GetModuleHandleA(NULL);
    SetLastError(MARK);
    window = CreateWindowExA(0, "STATIC", "InnoSetupLdrWindow", 0, 0, 0, 0, 0, NULL, NULL, module, NULL);
    put_value("window", window != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    put_value("style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" exstyle", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    put("\r\n");
    GetWindowRect(window, &got);
    put_rect("rects window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put("\r\n");
    n = GetWindowTextA(window, text, sizeof text);
    put_value("text", (DWORD)n);
    put(" ");
    put(text);
    n = GetClassNameA(window, text, sizeof text);
    put_value(" class", (DWORD)n);
    put(" ");
    put(text);
    put("\r\n");
    SetLastError(MARK);
    previous = (WNDPROC)SetWindowLongA(window, GWL_WNDPROC, (LONG)proc);
    put_value("subclass", previous != NULL);
    put_value(" error", GetLastError());
    put_value(" now", (WNDPROC)GetWindowLongA(window, GWL_WNDPROC) == proc);
    put("\r\n");
    put("send.call\r\n");
    sent = SendMessageA(window, LAUNCHER_MESSAGE, 0x2710u, 0);
    put_value("send", (DWORD)sent);
    put("\r\n");
    put("peek.call\r\n");
    count = 0;
    while (count < 20 && PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        put_value("peeked", msg.message);
        put("\r\n");
        DispatchMessageA(&msg);
        count++;
    }
    put("destroy.call\r\n");
    SetLastError(MARK);
    put_value("destroy", (DWORD)DestroyWindow(window));
    put_value(" error", GetLastError());
    put("\r\n");
    put("ovlstatic: end\r\n");
    ExitProcess(42);
}
