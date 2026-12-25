/*
 * 道具のウィンドウの様式 (WS_EX_TOOLWINDOW 0x80) の隠れた大きさ 0 のポップアップと、大きさ 0 の題名の欄のあるウィンドウを
 * 有効にせずに見せる SetWindowPos。体験版 b502b06fe9f1 (QLIE、Delphi の Forms の AllocateHWnd) は、既定の手続きのクラス
 * TPUtilWindow をこの様式で持ち主なしに作り、SetWindowLongA(GWL_WNDPROC) で手続きを替え、アプリのウィンドウ (様式 0x84CA0000、
 * 大きさ 0) を SetWindowPos (NOSIZE | NOMOVE | NOZORDER | NOACTIVATE | SHOWWINDOW) で見せる。
 * 終わりに同じ様式のウィンドウを ShowWindow で活性にし、GetActiveWindow がそれを返し、壊せば NULL に戻ることを見る。
 *
 * 他のプロセスが送る、lparam に DPI のある WM_GETICON は書かない。
 * 手続きは受けたときの最後のエラーを保つ (書き出しが変えないように)。それぞれの答え、最後のエラー (前に 1234)、届いたメッセージ、長方形と様式を書く。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);

#define MARK 1234u
#define GWL_WNDPROC (-4)
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)

static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void words(const char *name, const DWORD *at, int count) {
    int i;
    put(name);
    for (i = 0; i < count; i++) {
        put(i == 0 ? "=" : ",");
        put_hex(at[i]);
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD error = GetLastError();
    if (!logging || msg >= 0xC000u || (msg == 0x007Fu && lparam != 0)) {
        SetLastError(error);
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    put_value("  msg", msg);
    if (msg == 0x0046u || msg == 0x0047u) {
        put_value(" error", error);
        put_value(" after", ((const DWORD *)lparam)[1] != 0);
        words(" pos", (const DWORD *)lparam + 2, 5);
    } else if (msg == 0x0083u) {
        put_value(" wparam", wparam);
        words(" rect", (const DWORD *)lparam, 4);
    } else if (msg == WM_NCCREATE || msg == WM_CREATE) {
        const CREATESTRUCTA *cs = (const CREATESTRUCTA *)lparam;
        put_value(" style", (DWORD)cs->style);
        put_value(" ex_style", cs->ex_style);
    } else if (msg == 0x0003u || msg == 0x0005u || msg == 0x0018u || msg == 0x007Fu) {
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
    }
    put("\r\n");
    SetLastError(error);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    error = GetLastError();
    put_value("  end", msg);
    put_value(" result", (DWORD)result);
    if (msg == 0x0046u || msg == 0x0047u) {
        put_value(" error", error);
    }
    put("\r\n");
    SetLastError(error);
    return result;
}

static void state(const char *name, HWND hwnd) {
    RECT rect;
    put(name);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    put_value(" visible", (DWORD)IsWindowVisible(hwnd));
    GetWindowRect(hwnd, &rect);
    words(" window", (const DWORD *)&rect, 4);
    GetClientRect(hwnd, &rect);
    words(" client", (const DWORD *)&rect, 4);
    put_value(" active", GetActiveWindow() == hwnd);
    put_value(" focus", GetFocus() == hwnd);
    put("\r\n");
}

static void end(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put_value(name, value);
    put_value(" error", error);
    put("\r\n");
}

static HWND tool(const char *name, LPCSTR class_name, HINSTANCE instance) {
    HWND hwnd;
    logging = 1;
    SetLastError(MARK);
    hwnd = CreateWindowExA(0x80, class_name, "", WS_POPUP, 0, 0, 0, 0, NULL, NULL, instance, NULL);
    end(name, hwnd != NULL);
    logging = 0;
    state(name, hwnd);
    return hwnd;
}

static void drain(const char *name) {
    MSG msg;
    put(name);
    put("\r\n");
    logging = 1;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (msg.message < 0xC000u && msg.message != 0x007Fu) {
            put_value("  posted", msg.message);
            put("\r\n");
        }
        DispatchMessageA(&msg);
    }
    logging = 0;
}

void entry(void) {
    WNDCLASSA wc = {0, DefWindowProcA, 0, 0, NULL, NULL, NULL, NULL, NULL, "TPUtilWindow"};
    HWND first;
    HWND second;
    HWND app;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolpopup: start\r\n");
    wc.instance = GetModuleHandleA(NULL);
    RegisterClassA(&wc);
    wc.proc = proc;
    wc.class_name = "SakeTool";
    RegisterClassA(&wc);
    first = tool("tool.default", "TPUtilWindow", wc.instance);
    SetLastError(MARK);
    end("tool.default.wndproc", SetWindowLongA(first, GWL_WNDPROC, (LONG)proc) != 0);
    second = tool("tool.logged", "SakeTool", wc.instance);
    logging = 1;
    SetLastError(MARK);
    end("tool.default.destroy", (DWORD)DestroyWindow(first));
    SetLastError(MARK);
    end("tool.logged.destroy", (DWORD)DestroyWindow(second));
    app = CreateWindowExA(0, "SakeTool", "app", 0x84CA0000u, 0x200, 0x180, 0, 0, NULL, NULL, wc.instance, NULL);
    logging = 0;
    state("app", app);
    drain("drain.created");
    logging = 1;
    SetLastError(MARK);
    end("app.show", (DWORD)SetWindowPos(app, NULL, 0, 0, 0, 0, 0x57));
    logging = 0;
    state("app.shown", app);
    logging = 1;
    SetLastError(MARK);
    end("app.show.again", (DWORD)SetWindowPos(app, NULL, 0, 0, 0, 0, 0x57));
    drain("drain.shown");
    logging = 1;
    SetLastError(MARK);
    end("app.destroy", (DWORD)DestroyWindow(app));
    logging = 0;
    app = CreateWindowExA(0, "SakeTool", "app", 0x84CA0000u, 0x200, 0x180, 0, 0, NULL, NULL, wc.instance, NULL);
    ShowWindow(app, 10);
    state("app.activated", app);
    DestroyWindow(app);
    end("active.after", (DWORD)GetActiveWindow());
    put("toolpopup: exit\r\n");
    ExitProcess(42);
}
