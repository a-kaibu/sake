/*
 * WH_GETMESSAGE のフックを二つ掛け、CallNextHookEx で次を呼び、外すゲスト (user32。32 ビットと x64)。
 *
 * フックが受ける引数と MSG、呼ぶ順、UnhookWindowsHookEx の返り値と最後のエラーを書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef void *HHOOK;
typedef LRESULT(CALLBACK *HOOKPROC)(int code, WPARAM wparam, LPARAM lparam);

IMPORT HHOOK WINAPI SetWindowsHookExA(int id, HOOKPROC function, HINSTANCE module, DWORD thread);
IMPORT HHOOK WINAPI SetWindowsHookExW(int id, HOOKPROC function, HINSTANCE module, DWORD thread);
IMPORT BOOL WINAPI UnhookWindowsHookEx(HHOOK hook);
IMPORT LRESULT WINAPI CallNextHookEx(HHOOK hook, int code, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI GetCurrentThreadId(void);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

#define WH_GETMESSAGE 3
#define WM_APP 0x8000u
#define MARK 0x4d2u

static void value(const char *name, DWORD number) {
    put(name);
    put("=");
    put_hex(number);
}

static void seen(const char *who, int code, WPARAM wparam, LPARAM lparam) {
    const MSG *msg = (const MSG *)lparam;
    if (msg->message < WM_APP)
        return;
    put(who);
    value(" code", (DWORD)code);
    value(" removed", (DWORD)wparam);
    value(" message", msg->message);
    value(" wparam", (DWORD)msg->wparam);
    value(" lparam", (DWORD)msg->lparam);
    put("\r\n");
}

static LRESULT CALLBACK first(int code, WPARAM wparam, LPARAM lparam) {
    LRESULT next;
    seen("first", code, wparam, lparam);
    next = CallNextHookEx(NULL, code, wparam, lparam);
    value("  first next", (DWORD)next);
    put("\r\n");
    return 7;
}

/* second が次へ渡す code。 */
static int passed = -1;

static LRESULT CALLBACK second(int code, WPARAM wparam, LPARAM lparam) {
    LRESULT next;
    seen("second", code, wparam, lparam);
    /* 次のフックが受ける code は、渡した値の下の 16 ビット。 */
    next = CallNextHookEx(NULL, passed, wparam, lparam);
    value("  second next", (DWORD)next);
    put("\r\n");
    return next;
}

static void fetch(const char *name) {
    MSG msg;
    put(name);
    put("\r\n");
    PostMessageA(NULL, WM_APP + 1, 5, -2);
    SetLastError(MARK);
    GetMessageA(&msg, NULL, 0, 0);
    value("  got", (DWORD)msg.wparam);
    value(" error", GetLastError());
    put("\r\n");
}

static void unhook(const char *name, HHOOK hook) {
    BOOL done;
    SetLastError(MARK);
    done = UnhookWindowsHookEx(hook);
    put(name);
    value(" unhooked", (DWORD)done);
    value(" error", GetLastError());
    put("\r\n");
}

void entry(void) {
    DWORD thread = GetCurrentThreadId();
    HHOOK one, two;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("hookchain: start\r\n");
    one = SetWindowsHookExA(WH_GETMESSAGE, first, NULL, thread);
    two = SetWindowsHookExW(WH_GETMESSAGE, second, NULL, thread);
    fetch("both");
    passed = 0x12348001;
    fetch("wide code");
    unhook("second", two);
    fetch("first only");
    unhook("first", one);
    unhook("again", one);
    fetch("none");
    put("hookchain: end\r\n");
    ExitProcess(42);
}
