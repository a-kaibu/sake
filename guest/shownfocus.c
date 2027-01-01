/*
 * 隠れた親の中の、フォーカスのある隠れたボタンを ShowWindow で見せて隠すゲスト (user32。Notepad++ は隠れた板の
 * フォーカスのあるボタンを見せる)。
 *
 * 見せる・隠すの間にボタンと板と持ち主が受けるメッセージ、返り値、フォーカス、様式を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
#ifdef _WIN64
typedef long long LONG_PTR;
IMPORT LONG_PTR WINAPI SetWindowLongPtrA(HWND hwnd, int index, LONG_PTR value);
IMPORT LONG_PTR WINAPI GetWindowLongPtrA(HWND hwnd, int index);
#define SET_LONG SetWindowLongPtrA
#define GET_LONG GetWindowLongPtrA
#else
typedef long LONG_PTR;
IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
#define SET_LONG SetWindowLongA
#define GET_LONG GetWindowLongA
#endif

#define CLASS_NAME "SakeShownFocus"
#define GWL_STYLE_INDEX (-16)
#define GWL_WNDPROC_INDEX (-4)

static HWND owner, panel, button;
static WNDPROC button_proc;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static const char *whose(HWND hwnd) {
    if (hwnd == NULL)
        return "none";
    if (hwnd == owner)
        return "owner";
    if (hwnd == panel)
        return "panel";
    return hwnd == button ? "button" : "other";
}

static void log_message(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!logging)
        return;
    put("  ");
    put(whose(hwnd));
    put_value(" msg", msg);
    put_value(" wparam", (DWORD)wparam);
    put_value(" lparam", msg == 0x0021u || msg == 0x0047u || msg == 0x0046u ? 0 : (DWORD)lparam);
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    log_message(hwnd, msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK watch(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    log_message(hwnd, msg, wparam, lparam);
    return CallWindowProcA(button_proc, hwnd, msg, wparam, lparam);
}

static void show(const char *label, int command) {
    BOOL was;
    put(label);
    put("\r\n");
    logging = 1;
    SetLastError(0x4d2);
    was = ShowWindow(button, command);
    logging = 0;
    put_value("  was", (DWORD)was);
    put_value(" error", GetLastError());
    put_value(" style", (DWORD)GET_LONG(button, GWL_STYLE_INDEX));
    put(" focus=");
    put(whose(GetFocus()));
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = CLASS_NAME;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shownfocus: start\r\n");
    RegisterClassA(&wc);
    owner = CreateWindowExA(0, CLASS_NAME, "owner", 0x00CF0000u, 10, 20, 320, 200, NULL, NULL, wc.instance, NULL);
    panel = CreateWindowExA(0, CLASS_NAME, "panel", 0x40000000u, 0, 0, 200, 150, owner, NULL, wc.instance, NULL);
    button = CreateWindowExA(0, "BUTTON", "b", 0x4000000Bu, 4, 4, 60, 20, panel, NULL, wc.instance, NULL);
    button_proc = (WNDPROC)SET_LONG(button, GWL_WNDPROC_INDEX, (LONG_PTR)watch);
    SetFocus(button);
    put("focus=");
    put(whose(GetFocus()));
    put("\r\n");
    show("show", 5);
    show("show again", 5);
    show("hide", 0);
    put("shownfocus: end\r\n");
    ExitProcess(42);
}
