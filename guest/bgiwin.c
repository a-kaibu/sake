/*
 * 題名の欄のあるポップアップ (WS_EX_APPWINDOW) を隠したまま準備してから見せる縦断シナリオ。体験版 47d8 (BGI) の起動と同じ順に、
 * CS_OWNDC | CS_DBLCLKS のクラスで様式 0x80CA0000 のウィンドウを作り、作る途中で NULL のシステムメニューを引き、
 * 小さいアイコンを置き、画面の外で見せてすぐ隠し、様式の書き換えで WS_VISIBLE を立て、SetWindowPos と ShowWindow で見せる。
 *
 * 届くメッセージの書き方は guest/proclog.h。各段の後に戻り値・最後のエラー・様式・長方形を書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "proclog.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadImageA(HINSTANCE instance, LPCSTR name, UINT type, int cx, int cy, UINT flags);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI AdjustWindowRectEx(RECT *rect, DWORD style, BOOL menu, DWORD ex_style);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PeekMessageW(MSG *msg, HWND hwnd, UINT first, UINT last, UINT remove);
IMPORT LRESULT WINAPI DispatchMessageW(const MSG *msg);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetForegroundWindow(void);

#define STYLE 0x80CA0000u
#define EX_STYLE 0x00040000u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define HWND_NOTOPMOST ((HWND)-2)
#define WM_SETICON 0x0080u

static void step(const char *name) {
    put(name);
    put("\r\n");
    depth++;
    SetLastError(MARK);
}

static void done(const char *name, DWORD value) {
    DWORD error = GetLastError();
    depth--;
    put_value(name, value);
    put_value(" error", error);
    put("\r\n");
}

static void state(HWND window) {
    RECT got;
    GetWindowRect(window, &got);
    put_rect("state window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" ex", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    put_value(" visible", (DWORD)IsWindowVisible(window));
    put_value(" foreground", GetForegroundWindow() == window);
    put("\r\n");
}

static LRESULT CALLBACK main_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_CREATE) {
        HMENU menu;
        BOOL was;
        SetLastError(MARK);
        menu = GetSystemMenu(NULL, FALSE);
        put_value("create.system_menu", (DWORD)menu);
        put_value(" error", GetLastError());
        SetLastError(MARK);
        was = EnableMenuItem(menu, 0xF060u, 0);
        put_value(" enable", (DWORD)was);
        put_value(" error", GetLastError());
        put("\r\n");
        return 0;
    }
    return proc(hwnd, msg, wparam, lparam);
}

static void pump(const char *name) {
    MSG msg;
    DWORD count = 0;
    step(name);
    while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
        indent();
        put_value("queued", msg.message >= 0xC000u ? 0xC000u : msg.message);
        put_value(" own", msg.hwnd != NULL);
        put_value(" wparam", msg.message >= 0xC000u ? 0u : msg.wparam);
        put("\r\n");
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
        count++;
        if (count > 40u) {
            break;
        }
    }
    done("pumped", count);
}

static void icon(HWND window) {
    HANDLE small;
    HANDLE again;
    LRESULT old;
    SetLastError(MARK);
    small = LoadImageA(GetModuleHandleW(NULL), (LPCSTR)101, 1, 16, 16, 0x8000u);
    put_value("small.loaded", small != NULL);
    put_value(" error", GetLastError());
    SetLastError(MARK);
    again = LoadImageA(GetModuleHandleW(NULL), (LPCSTR)101, 1, 16, 16, 0x8000u);
    put_value(" again", small == again);
    put_value(" error", GetLastError());
    put_value(" is_class", small == class_icon);
    put("\r\n");
    step("seticon.call");
    old = SendMessageW(window, WM_SETICON, 0, (LPARAM)small);
    done("seticon", (DWORD)old);
    step("geticon.call");
    old = SendMessageW(window, WM_GETICON, 0, 0);
    done("geticon", old == (LRESULT)small);
    step("seticon2.call");
    old = SendMessageW(window, WM_SETICON, 0, (LPARAM)small);
    done("seticon2", old == (LRESULT)small);
}

void entry(void) {
    WNDCLASSEXW wc;
    HWND window;
    RECT rect = {0, 0, 800, 600};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("bgiwin: start\r\n");
    class_icon = LoadIconA(GetModuleHandleW(NULL), (LPCSTR)101);
    wc.size = sizeof(wc);
    wc.style = 0x28u;
    wc.proc = main_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleW(NULL);
    wc.icon = class_icon;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = L"SakeBgi - Main window";
    wc.icon_small = NULL;
    SetLastError(MARK);
    put_value("class", RegisterClassExW(&wc) != 0);
    put_value(" error", GetLastError());
    wc.style = 0x3020u;
    wc.class_name = L"SakeBgi - Child window";
    SetLastError(MARK);
    put_value(" child", RegisterClassExW(&wc) != 0);
    put_value(" error", GetLastError());
    put("\r\n");
    SetLastError(MARK);
    put_value("adjust", (DWORD)AdjustWindowRectEx(&rect, STYLE, FALSE, EX_STYLE));
    put_value(" error", GetLastError());
    put_rect(" rect", &rect);
    put("\r\n");
    step("create.call");
    window = CreateWindowExW(EX_STYLE, L"SakeBgi - Main window", L"\x30AF\x30C0\x30F3 trial", STYLE, 0x68, 0x35, 0x330, 0x27F,
                             NULL, NULL, GetModuleHandleW(NULL), NULL);
    done("created", window != NULL);
    state(window);
    icon(window);
    step("away.call");
    done("away", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0x2000, 0x1800, 0, 0, 0x559));
    state(window);
    step("hide.call");
    done("hide", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0, 0, 0x59B));
    state(window);
    step("style.call");
    done("style", (DWORD)SetWindowLongA(window, GWL_STYLE, (LONG)(STYLE | 0x10000000u)));
    state(window);
    step("size.call");
    done("size", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0x330, 0x27F, 0x10A));
    state(window);
    step("style2.call");
    done("style2", (DWORD)SetWindowLongA(window, GWL_STYLE, (LONG)(STYLE | 0x10000000u)));
    step("size2.call");
    done("size2", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0x330, 0x27F, 0x10A));
    pump("pump.call");
    step("frame.call");
    done("frame", (DWORD)SetWindowPos(window, NULL, 100, 65, 0, 0, 0x25));
    state(window);
    step("show.call");
    done("show", (DWORD)ShowWindow(window, 1));
    state(window);
    step("update.call");
    done("update", (DWORD)UpdateWindow(window));
    pump("pump2.call");
    state(window);
    step("destroy.call");
    done("destroy", (DWORD)DestroyWindow(window));
    put("bgiwin: end\r\n");
    ExitProcess(42);
}
