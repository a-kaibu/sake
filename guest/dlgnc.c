/*
 * IsDialogMessageA が、クライアントの外の左のボタンと動きのメッセージ (WM_NCMOUSEMOVE から WM_NCLBUTTONDBLCLK) をどう扱うかを問う。窓と子の手続きが
 * 呼び出しの間に受けたメッセージと、答えを書く。呼び出しの間の手続きは 0 を返す。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI IsDialogMessageA(HWND hwnd, MSG *msg);

#define CLASS_NAME "SakeDlgNc"
#define CHILD_CLASS "SakeDlgNcChild"
#define WS_CHILD_VISIBLE 0x50000000u

/* IsDialogMessageA の中で受けたメッセージだけを書く。 */
static BOOL asking;
static HWND window;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (asking) {
        put(hwnd == window ? "window" : "child");
        put_value(" msg", msg);
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        put("\r\n");
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void ask(const char *name, HWND target, UINT message) {
    MSG msg;
    BOOL answer;
    msg.hwnd = target;
    msg.message = message;
    msg.wparam = 0;
    msg.lparam = 0x00320032;
    msg.time = 0;
    msg.pt.x = 50;
    msg.pt.y = 50;
    put("== ");
    put(name);
    put_value(" msg", message);
    put("\r\n");
    asking = TRUE;
    answer = IsDialogMessageA(window, &msg);
    asking = FALSE;
    line("answer", (DWORD)answer);
}

void entry(void) {
    static const UINT messages[] = {0x00A0u, 0x00A1u, 0x00A2u, 0x00A3u};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND child;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgnc: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    wc.class_name = CHILD_CLASS;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, CLASS_NAME, "dialog", 0x00CF0000u, 40, 40, 300, 180, NULL, NULL, module, NULL);
    child = CreateWindowExA(0, CHILD_CLASS, "child", WS_CHILD_VISIBLE, 10, 10, 100, 40, window, NULL, module, NULL);
    for (i = 0; i < (int)(sizeof messages / sizeof messages[0]); i++) {
        ask("window", window, messages[i]);
        ask("child", child, messages[i]);
    }
    put("dlgnc: end\r\n");
    ExitProcess(42);
}
