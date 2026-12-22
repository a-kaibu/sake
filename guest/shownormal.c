/*
 * 作ったままの隠れた枠つきのウィンドウを ShowWindow(SW_SHOWNORMAL) で見せる縦断シナリオ (体験版 2037、Softpal)。
 *
 * 体験版と同じく、メニューの無い様式 WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX | WS_CLIPCHILDREN |
 * WS_CLIPSIBLINGS (0x06CB0000) のウィンドウを作り、メッセージを取り出してから見せる。大きさは、カーソルのある画面の中央に掛からない
 * 0x160x0x13F。体験版は利用者が起動するので前面を取れる。
 * 前のゲストの入力に依らず同じになるよう、初めに最後の入力を受けたことにする。見せた後に取り出すメッセージと、見えているウィンドウへの二度目の ShowWindow(SW_SHOWNORMAL) も書く。
 */
#include "out.h"
#define SHOWLOG_IME_VARIES
#include "showlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);

#define WS_TRIAL 0x06CB0000u

static HWND window;

static void call(const char *name) {
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
}

static void done(const char *name, DWORD result) {
    DWORD error = GetLastError();
    depth--;
    put_value(name, result);
    put_value(" error", error);
    put("\r\n");
}

static void drain(const char *name) {
    MSG msg;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        /* 自分の窓あてだけを書く: IME の窓あて (0x60) は、届く数と時点が実行ごとに変わる。 */
        if (msg.message < 0xC000u && msg.hwnd == window) {
            put(name);
            put_value(".peek", msg.message);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

static void where(const char *name) {
    put(name);
    put_value(".visible", (DWORD)IsWindowVisible(window));
    put_value(" focus", GetFocus() == window);
    put_value(" foreground", GetForegroundWindow() == window);
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("shownormal: start\r\n");
    put_value("last_input", take_last_input());
    put("\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeShowNormal";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    call("create");
    window = CreateWindowExA(0, "SakeShowNormal", "SakeShowNormal", WS_TRIAL, 0x68, 0x40, 0x160, 0x13f, NULL, NULL, wc.instance, NULL);
    done("create", window != NULL);
    drain("created");
    where("hidden");
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOWNORMAL));
    where("shown");
    drain("shown");
    call("show.again");
    done("show.again", (DWORD)ShowWindow(window, SW_SHOWNORMAL));
    drain("again");
    where("end");
    call("destroy");
    done("destroy", (DWORD)DestroyWindow(window));
    put("shownormal: end\r\n");
    ExitProcess(42);
}
