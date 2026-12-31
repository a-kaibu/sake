/*
 * 活性でフォーカスのある一番外の窓の DestroyWindow。持ち物なし、フォーカスのある子あり、隠れた持たれた窓ありの三通りで、
 * 届くメッセージ (guest/winlog.h) と壊した後の活性・フォーカスを書く。
 */
#include "winlog.h"

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT int WINAPI GetSystemMetrics(int index);

static HINSTANCE module;

static HWND make(const char *name, int slot, HWND parent, DWORD style) {
    HWND window;
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeKill", name, style, 60, 60, 300, 200, parent, NULL, module, NULL);
    put_value(name, window != NULL);
    put("\r\n");
    return window;
}

static void destroy(const char *name, HWND window) {
    BOOL answer;
    DWORD error;
    put_window("before active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put("\r\n");
    logging = 1;
    call_begin(name);
    answer = DestroyWindow(window);
    error = GetLastError();
    depth--;
    put(name);
    put_value(" answer", (DWORD)answer);
    put_value(" error", error);
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put("\r\n");
    drain();
    logging = 0;
}

static void round(const char *label, int child, int owned, int base) {
    HWND top;
    put(label);
    put("\r\n");
    top = make("top", base, NULL, 0x00CF0000u);
    ShowWindow(top, 5);
    if (child) {
        SetFocus(make("child", base + 1, top, 0x50000000u));
    }
    if (owned) {
        make("popup", base + 2, top, 0x80000000u);
    }
    drain();
    destroy(label, top);
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    GetSystemMetrics(0);
    put("killactive: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeKill";
    RegisterClassA(&wc);
    /* 最初の活性化はプロセスがそのとき前面かで変わるので、捨てる一回を先にする。 */
    round("warm", 0, 0, 0);
    round("plain", 0, 0, 0);
    round("child", 1, 0, 0);
    round("owned", 0, 1, 0);
    put("killactive: end\r\n");
    ExitProcess(42);
}
