/*
 * WINNLSEnableIME を問うゲスト (user32)。体験版 4025deebff58 はウィンドウを見せてフォーカスを移した後に
 * WINNLSEnableIME(ウィンドウ, FALSE) で IME を止め、終わるときに TRUE で戻す。
 *
 * 呼ぶ前に 1234 を最後のエラーにし、答えと最後のエラーと、呼ぶ間に手続きへ届くメッセージを書く。ウィンドウを作る前の NULL、
 * フォーカスのあるウィンドウ、NULL の順に、FALSE・TRUE を続けて二度ずつ呼ぶ。IME を止めたままウィンドウを壊し、次のウィンドウを
 * 見せてフォーカスを移す間のメッセージも書く。機械の IME で変わる WM_IME_NOTIFY と WM_SETFOCUS の間の
 * エラーは書かない。
 */
#include "out.h"
#include "user.h"

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI WINNLSEnableIME(HWND hwnd, BOOL enable);

#define MARK 1234u
#define WM_IME_NOTIFY 0x0282u
#define WM_SETFOCUS 0x0007u

static BOOL inside;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (!inside || msg >= 0xC000u || msg == 0x003Du || msg == WM_IME_NOTIFY) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put("  proc msg=");
    put_hex(msg);
    if (msg != WM_SETFOCUS) {
        put(" error=");
        put_hex(GetLastError());
    }
    /* WM_ERASEBKGND の wParam は DC。 */
    if (msg != 0x0014u) {
        put(" wparam=");
        put_hex(wparam);
    }
    if (msg != 0x0046u && msg != 0x0047u && msg != 0x001Cu && msg != 0x0014u) {
        put(" lparam=");
        put_hex((DWORD)lparam);
    }
    put("\r\n");
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    put("  ret msg=");
    put_hex(msg);
    put(" result=");
    put_hex((DWORD)result);
    if (msg != WM_SETFOCUS) {
        put(" error=");
        put_hex(GetLastError());
    }
    put("\r\n");
    return result;
}

static void enable(const char *name, HWND window, BOOL on) {
    BOOL answer;
    SetLastError(MARK);
    inside = TRUE;
    answer = WINNLSEnableIME(window, on);
    inside = FALSE;
    put(name);
    put("=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("winnls: start\r\n");
    /* WINNLSEnableIME の後の最初の GetSystemMetrics の準備は問わないので、先に済ませる。 */
    put("screen=");
    put_hex(GetSystemMetrics(0) != 0);
    put("\r\n");
    enable("first.null.off", NULL, FALSE);
    enable("first.null.on", NULL, TRUE);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeWinnls";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeWinnls", "SakeWinnls", 0x80000000u, 0, 0, 320, 240, NULL, NULL, wc.instance, NULL);
    ShowWindow(window, 5);
    put("focused=");
    put_hex(SetFocus(window) == window);
    put("\r\n");
    enable("window.off", window, FALSE);
    enable("window.off.again", window, FALSE);
    enable("window.on", window, TRUE);
    enable("window.on.again", window, TRUE);
    enable("window.off.later", window, FALSE);
    enable("null.off", NULL, FALSE);
    enable("null.on", NULL, TRUE);
    enable("null.on.again", NULL, TRUE);
    enable("window.off.last", window, FALSE);
    put("destroy.call\r\n");
    inside = TRUE;
    DestroyWindow(window);
    inside = FALSE;
    window = CreateWindowExA(0, "SakeWinnls", "SakeWinnls", 0x80000000u, 0, 0, 320, 240, NULL, NULL, wc.instance, NULL);
    put("show.call\r\n");
    inside = TRUE;
    ShowWindow(window, 5);
    inside = FALSE;
    enable("next.off", window, FALSE);
    enable("next.on", window, TRUE);
    DestroyWindow(window);
    put("winnls: end\r\n");
    ExitProcess(42);
}
