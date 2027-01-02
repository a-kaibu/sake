/*
 * WH_CALLWNDPROC のフックを掛け、自分のウィンドウへ送るメッセージでフックと手続きの受けるものを書くゲスト (user32。32 ビットと x64)。
 *
 * IME などのウィンドウ宛てと、送り方に依らないメッセージは書かない。フックが受ける引数と CWPSTRUCT、フックと手続きに渡る番地、
 * フックの書き換え、二つのフックの順、送らない呼び方 (投函と CallWindowProc) を書く。WM_CREATE は実機が sake に無いウィンドウにも
 * 送るので、フックでは書かず、自分の手続きが受けたときに直前のフックが見たものと比べる。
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
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int length);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, const char *text);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define WH_CALLWNDPROC 4
#define WM_APP 0x8000u
#define WM_SETTEXT_ 0x000Cu
#define BM_GETCHECK_ 0x00F0u
#define CLASS_NAME "SakeCallSend"

static HWND main_window, button;
/* フックが WM_CREATE と WM_SETTEXT で受けた lParam。 */
static LPARAM created, texted;
/* フックが WM_CREATE で最後に受けた hwnd。 */
static HWND creating;
/* second が CallNextHookEx を呼ぶか。 */
static int passes = 1;

/* 自分のクラスのウィンドウか。 */
static int ours(HWND hwnd) {
    char name[32];
    return GetClassNameA(hwnd, name, sizeof name) > 0 && name[0] == 'S' && name[1] == 'a';
}

static int watched(HWND hwnd, UINT message) {
    (void)hwnd;
    return message == WM_SETTEXT_ || message == BM_GETCHECK_ || message >= WM_APP;
}

static void value(const char *name, DWORD number) {
    put(name);
    put("=");
    put_hex(number);
}

static void seen(const char *who, int code, WPARAM wparam, LPARAM lparam) {
    const CWPSTRUCT_ *sent = (const CWPSTRUCT_ *)lparam;
    if (sent->message == 0x0001 && ours(sent->hwnd)) {
        created = sent->lparam;
        creating = sent->hwnd;
        /* 先頭の欄 (lpCreateParams) を書き換える。 */
        *(UINT_PTR *)sent->lparam = 0x77;
    }
    if (!watched(sent->hwnd, sent->message))
        return;
    put(who);
    value(" code", (DWORD)code);
    value(" mine", (DWORD)wparam);
    put(sent->hwnd == button ? " button" : " other");
    value(" message", sent->message);
    value(" wparam", (DWORD)sent->wparam);
    put("\r\n");
    if (sent->message == WM_SETTEXT_)
        texted = sent->lparam;
}

static LRESULT CALLBACK first(int code, WPARAM wparam, LPARAM lparam) {
    seen("first", code, wparam, lparam);
    CallNextHookEx(NULL, code, wparam, lparam);
    return 7;
}

static LRESULT CALLBACK second(int code, WPARAM wparam, LPARAM lparam) {
    CWPSTRUCT_ *sent = (CWPSTRUCT_ *)lparam;
    seen("second", code, wparam, lparam);
    if (sent->message == WM_APP + 2) {
        sent->wparam = 99;
        sent->message = WM_APP + 9;
    }
    if (passes)
        return CallNextHookEx(NULL, code, wparam, lparam);
    return 0;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0001) {
        value("  create hooked", (DWORD)(hwnd == creating));
        value(" same", (DWORD)(lparam == created));
        value(" params", (DWORD)*(const UINT_PTR *)lparam);
        put("\r\n");
    }
    if (watched(hwnd, msg)) {
        put("  proc");
        value(" message", msg);
        value(" wparam", (DWORD)wparam);
        if (msg == WM_SETTEXT_)
            value(" same", (DWORD)(lparam == texted));
        put("\r\n");
    }
    if (msg >= WM_APP)
        return 5;
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void send(const char *name, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    put("[");
    put(name);
    put("]\r\n");
    result = SendMessageA(hwnd, message, wparam, lparam);
    value("  result", (DWORD)result);
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    HHOOK one, two;
    MSG msg;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = CLASS_NAME;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    RegisterClassA(&wc);
    one = SetWindowsHookExA(WH_CALLWNDPROC, first, NULL, GetCurrentThreadId());
    two = SetWindowsHookExA(WH_CALLWNDPROC, second, NULL, GetCurrentThreadId());
    value("hooked", (DWORD)(one != NULL && two != NULL && one != two));
    put("\r\n[create]\r\n");
    main_window = CreateWindowExA(0, CLASS_NAME, "main", 0x00CF0000u, 10, 20, 320, 200, NULL, NULL, wc.instance, NULL);
    button = CreateWindowExA(0, "BUTTON", "b", 0x50010000u, 4, 4, 60, 20, main_window, NULL, wc.instance, NULL);
    send("app", main_window, WM_APP + 1, 3, 4);
    send("changed by the hook", main_window, WM_APP + 2, 3, 4);
    send("button", button, BM_GETCHECK_, 0, 0);
    send("text", main_window, WM_SETTEXT_, 0, (LPARAM) "t");
    put("[set window text]\r\n");
    SetWindowTextA(main_window, "u");
    passes = 0;
    send("second keeps it", main_window, WM_APP + 3, 0, 0);
    passes = 1;
    put("[posted]\r\n");
    PostMessageA(main_window, WM_APP + 4, 0, 0);
    while (PeekMessageA(&msg, NULL, WM_APP, WM_APP + 100, 1)) {
        DispatchMessageA(&msg);
    }
#ifndef _WIN64
    /* CallWindowProcA は 32 ビットの関数表にだけある。 */
    put("[call window proc]\r\n");
    CallWindowProcA(proc, main_window, WM_APP + 5, 0, 0);
#endif
    value("removed", (DWORD)UnhookWindowsHookEx(two));
    put("\r\n");
    send("one left", main_window, WM_APP + 6, 0, 0);
    UnhookWindowsHookEx(one);
    send("none left", main_window, WM_APP + 7, 0, 0);
    ExitProcess(42);
}
