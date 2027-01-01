/*
 * WH_CALLWNDPROC のフックが、どのメッセージをいつ受けるかを測るゲスト (user32。32 ビットと x64)。
 *
 * 自分のクラスのウィンドウとシステムのクラスのボタンの作成・送信・表示・フォーカス・破棄の間に、フックの受ける CWPSTRUCT と
 * 手続きの受けるメッセージを並べて書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef void *HHOOK;
typedef LRESULT(CALLBACK *HOOKPROC)(int code, WPARAM wparam, LPARAM lparam);

typedef struct {
    LPARAM lparam;
    WPARAM wparam;
    UINT message;
    HWND hwnd;
} CWPSTRUCT_;

IMPORT HHOOK WINAPI SetWindowsHookExA(int id, HOOKPROC function, HINSTANCE module, DWORD thread);
IMPORT BOOL WINAPI UnhookWindowsHookEx(HHOOK hook);
IMPORT LRESULT WINAPI CallNextHookEx(HHOOK hook, int code, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, const char *text);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

#define WH_CALLWNDPROC 4
#define WM_APP 0x8000u
#define CLASS_NAME "SakeCallWnd"

static HWND main_window, button;

static const char *whose(HWND hwnd) {
    if (hwnd == NULL)
        return "none";
    if (hwnd == main_window)
        return "main";
    return hwnd == button ? "button" : "other";
}

static void say(const char *who, const char *window, UINT message) {
    put(who);
    put(" ");
    put(window);
    put(" ");
    put_hex(message);
    put("\r\n");
}

static LRESULT CALLBACK hook(int code, WPARAM wparam, LPARAM lparam) {
    const CWPSTRUCT_ *sent = (const CWPSTRUCT_ *)lparam;
    put("hook code=");
    put_hex((DWORD)code);
    put(" mine=");
    put_hex((DWORD)wparam);
    put(" ");
    say("", whose(sent->hwnd), sent->message);
    return CallNextHookEx(NULL, code, wparam, lparam);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    say("proc", hwnd == main_window || main_window == NULL ? "main" : "other", msg);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void step(const char *name) {
    put("[");
    put(name);
    put("]\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    HHOOK installed;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = CLASS_NAME;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("callwnd: start\r\n");
    RegisterClassA(&wc);
    installed = SetWindowsHookExA(WH_CALLWNDPROC, hook, NULL, GetCurrentThreadId());
    step("create main");
    main_window = CreateWindowExA(0, CLASS_NAME, "main", 0x00CF0000u, 10, 20, 320, 200, NULL, NULL, wc.instance, NULL);
    step("create button");
    button = CreateWindowExA(0, "BUTTON", "b", 0x50010000u, 4, 4, 60, 20, main_window, NULL, wc.instance, NULL);
    step("send");
    SendMessageA(main_window, WM_APP + 1, 0, 0);
    SendMessageA(button, 0x00F0u /* BM_GETCHECK */, 0, 0);
    step("text");
    SetWindowTextA(button, "c");
    step("show");
    ShowWindow(main_window, 5);
    step("focus");
    SetFocus(button);
    step("destroy");
    DestroyWindow(main_window);
    UnhookWindowsHookEx(installed);
    put("callwnd: end\r\n");
    ExitProcess(42);
}
