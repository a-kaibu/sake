/*
 * 作った後で動かした隠れた枠つきのウィンドウを ShowWindow(SW_SHOW) で見せる縦断シナリオ (体験版 e155、NeXAS)。
 *
 * 体験版と同じく、様式 WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN (0x02CA0000) の 0x400x0x400 の窓を原点に作り、
 * メッセージを取り出し、MoveWindow で (0x68, 0x40)・0x160x0x13F (カーソルのある画面の中央に掛からない大きさ) にし、
 * 枠を変える SetWindowPos (0x37) を二度、同じ長方形への MoveWindow の後で見せる。MoveWindow が WM_SIZE と WM_MOVE を送った後なので、見せるときにもう一度送るかを見る。見せた後に
 * 取り出すメッセージ、見えている窓への二度目の ShowWindow(SW_SHOW)、SetForegroundWindow を頼まない前面の窓も書く。
 */
#include "out.h"
#include "user.h"
#define SHOWLOG_IME_VARIES
#include "showlog.h"
#include "composed.h"

IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);

#define WS_TRIAL 0x02CA0000u
#define SW_SHOW 5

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
    put("showmoved: start\r\n");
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
    wc.class_name = "SakeShowMoved";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    call("create");
    window = CreateWindowExA(0, "SakeShowMoved", "SakeShowMoved", WS_TRIAL, 0, 0, 0x400, 0x400, NULL, NULL, wc.instance, NULL);
    done("create", window != NULL);
    composed(window);
    drain("created");
    call("move");
    done("move", (DWORD)MoveWindow(window, 0x68, 0x40, 0x160, 0x13f, 1));
    call("frame.topmost");
    done("frame.topmost", (DWORD)SetWindowPos(window, (HWND)-1, 0, 0, 0, 0, 0x37));
    call("frame.notopmost");
    done("frame.notopmost", (DWORD)SetWindowPos(window, (HWND)-2, 0, 0, 0, 0, 0x37));
    call("move.same");
    done("move.same", (DWORD)MoveWindow(window, 0x68, 0x40, 0x160, 0x13f, 1));
    drain("moved");
    where("hidden");
    call("show");
    done("show", (DWORD)ShowWindow(window, SW_SHOW));
    where("shown");
    drain("shown");
    call("show.again");
    done("show.again", (DWORD)ShowWindow(window, SW_SHOW));
    drain("again");
    where("end");
    call("destroy");
    done("destroy", (DWORD)DestroyWindow(window));
    put("showmoved: end\r\n");
    ExitProcess(42);
}
