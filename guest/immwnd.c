/*
 * 既定の IME のウィンドウの縦断シナリオ (imm32 の ImmGetDefaultIMEWnd と、そこへの WM_IME_CONTROL)。体験版 47d8 (BGI) は起動で
 * 自分のウィンドウの既定の IME のウィンドウを引き、IMC_CLOSESTATUSWINDOW (0x21) を送ってから入力文脈を外し、
 * 終わりに IMC_OPENSTATUSWINDOW (0x22) を送る。
 *
 * 引いた値は NULL かどうかと、同じかどうかだけを書く。自分のウィンドウに届くメッセージは guest/proclog.h の書き方で書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "proclog.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI ImmGetDefaultIMEWnd(HWND hwnd);
IMPORT HANDLE WINAPI ImmAssociateContext(HWND hwnd, HANDLE context);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);

static HWND ask(const char *name, HWND of) {
    HWND got;
    SetLastError(MARK);
    got = ImmGetDefaultIMEWnd(of);
    put(name);
    put_value(".present", got != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    return got;
}

static void control(const char *name, HWND ime, WPARAM command) {
    LRESULT got;
    put(name);
    put("\r\n");
    depth++;
    SetLastError(MARK);
    got = SendMessageW(ime, 0x283u, command, 0);
    depth--;
    put_value("answer", (DWORD)got);
    put_value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSEXW wc;
    HWND window;
    HWND ime;
    HANDLE context;
    WCHAR name[32];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("immwnd: start\r\n");
    ask("before_windows", NULL);
    wc.size = sizeof(wc);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleW(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = L"SakeImmWnd";
    wc.icon_small = NULL;
    RegisterClassExW(&wc);
    window = CreateWindowExW(0, L"SakeImmWnd", L"imm", WS_POPUP, 0, 0, 100, 100, NULL, NULL, wc.instance, NULL);
    ime = ask("window", window);
    put_value("same_again", ime == ask("again", window));
    put("\r\n");
    put_value("same_null", ime == ask("null", NULL));
    put("\r\n");
    put_value("is_window", (DWORD)IsWindow(ime));
    name[0] = 0;
    put_value(" class_units", (DWORD)GetClassNameW(ime, name, 32));
    put_wide(" class", name);
    put_value(" own_thread", GetWindowThreadProcessId(ime, NULL) == GetCurrentThreadId());
    put_value(" style", (DWORD)GetWindowLongW(ime, -16));
    put("\r\n");
    control("close.call", ime, 0x21u);
    control("close2.call", ime, 0x21u);
    SetLastError(MARK);
    context = ImmAssociateContext(window, NULL);
    put_value("detached", context != NULL);
    put_value(" error", GetLastError());
    put("\r\n");
    put_value("same_detached", ime == ask("detached_window", window));
    put("\r\n");
    ImmAssociateContext(window, context);
    control("open.call", ime, 0x22u);
    control("null_target.call", NULL, 0x22u);
    DestroyWindow(window);
    put("immwnd: end\r\n");
    ExitProcess(42);
}
