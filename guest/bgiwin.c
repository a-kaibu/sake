/*
 * 題名の欄のあるポップアップ (WS_EX_APPWINDOW) を隠したまま準備してから見せる縦断シナリオ。体験版 47d8 (BGI) の起動と同じ順に、
 * CS_OWNDC | CS_DBLCLKS のクラスで様式 0x80CA0000 のウィンドウを作り、作る途中で NULL のシステムメニューを引き、
 * 小さいアイコンを置き、画面の外で見せてすぐ隠し、様式の書き換えで WS_VISIBLE を立て、SetWindowPos と ShowWindow で見せる。
 *
 * 届くメッセージの書き方は guest/proclog.h。各段の後に戻り値・最後のエラー・様式・長方形を書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "proclog.h"

/* guest/bgigrow.c は、前面になった後で画面の外のまま大きさを変え、体験版 47d8 と同じ所 (左端が画面の外) へ動かす。 */
#ifndef BGI_NAME
#define BGI_NAME "bgiwin"
#define BGI_FRAME_X 100
#endif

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
IMPORT int WINAPI GetSystemMetrics(int index);

#define STYLE 0x80CA0000u
#define EX_STYLE 0x00040000u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define HWND_NOTOPMOST ((HWND)-2)
#define WM_SETICON 0x0080u
#define WM_TIMER 0x0113u

/* 機械の IME が自分の用に送り、番号と値が実行ごとに変わるメッセージ (題名のない 0x60 と 0x164、時計) と、タスクバーを持つ
 * シェルが動いていれば後から投函する登録したメッセージ (TaskbarButtonCreated)。このゲストは時計も登録したメッセージも作らない。 */
static BOOL machine_own(UINT msg) {
    return msg == WM_TIMER || msg == 0x0060u || msg == 0x0164u || msg >= 0xC000u;
}

/* 他のプロセスから届くメッセージを受ける間や、前面になって機械の IME が動く間に最後のエラーが変わり、値が機械や実行ごとに変わる段。最後のエラーを 0 に置き直して書く。 */
static BOOL noisy;

static void step(const char *name) {
    put(name);
    put("\r\n");
    depth++;
    SetLastError(MARK);
}

static void done(const char *name, DWORD value) {
    DWORD error = noisy ? 0u : GetLastError();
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
    if (noisy) {
        SetLastError(0);
    }
    if (machine_own(msg)) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if (msg == WM_GETMINMAXINFO) {
        /* 大きさの限りは画面の大きさで決まるので、画面の大きさ (SM_CXSCREEN・SM_CYSCREEN) と動かせる限り (SM_CXMAXTRACK・SM_CYMAXTRACK) との差を書く。 */
        POINT *points = (POINT *)lparam;
        DWORD error = GetLastError();
        LRESULT result;
        indent();
        put_value("minmax error", error);
        put_value(" wparam", wparam);
        put_value(" size", (DWORD)(points[1].x - GetSystemMetrics(0)));
        put_value(",", (DWORD)(points[1].y - GetSystemMetrics(1)));
        put_value(" at", (DWORD)points[2].x);
        put_value(",", (DWORD)points[2].y);
        put_value(" min", (DWORD)points[3].x);
        put_value(",", (DWORD)points[3].y);
        put_value(" max", (DWORD)(points[4].x - GetSystemMetrics(59)));
        put_value(",", (DWORD)(points[4].y - GetSystemMetrics(60)));
        SetLastError(error);
        result = DefWindowProcW(hwnd, msg, wparam, lparam);
        error = GetLastError();
        put_value(" result", (DWORD)result);
        put_value(" error", error);
        put("\r\n");
        SetLastError(error);
        return result;
    }
    if (msg == WM_SETICON) {
        /* アイコンのハンドルは実行ごとに変わるので、NULL かどうかだけを書く。 */
        LRESULT result;
        DWORD error = GetLastError();
        indent();
        put_value("seticon error", error);
        put_value(" wparam", wparam);
        put_value(" icon", lparam != 0);
        SetLastError(error);
        result = DefWindowProcW(hwnd, msg, wparam, lparam);
        error = GetLastError();
        put_value(" result", result != 0);
        put_value(" same", result == lparam);
        put_value(" error", error);
        put("\r\n");
        SetLastError(error);
        return result;
    }
    return proc(hwnd, msg, wparam, lparam);
}

static void pump(const char *name) {
    MSG msg;
    DWORD count = 0;
    BOOL before = noisy;
    noisy = TRUE;
    step(name);
    while (PeekMessageW(&msg, NULL, 0, 0, PM_REMOVE)) {
        if (machine_own(msg.message)) {
            DispatchMessageW(&msg);
            continue;
        }
        indent();
        put_value("queued", msg.message);
        put_value(" own", msg.hwnd != NULL);
        put_value(" wparam", msg.wparam);
        put("\r\n");
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
        count++;
        if (count > 40u) {
            break;
        }
    }
    done("pumped", count);
    noisy = before;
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
    done("seticon", old != 0);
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
    put(BGI_NAME ": start\r\n");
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
    noisy = TRUE;
    step("size.call");
    done("size", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0x330, 0x27F, 0x10A));
    noisy = FALSE;
    state(window);
    step("style2.call");
    done("style2", (DWORD)SetWindowLongA(window, GWL_STYLE, (LONG)(STYLE | 0x10000000u)));
    step("size2.call");
    done("size2", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0x330, 0x27F, 0x10A));
#ifdef BGI_GROW
    step("grow.call");
    done("grow", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0x410, 0x267, 0x10A));
    state(window);
    step("grow2.call");
    done("grow2", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0x410, 0x267, 0x10A));
    step("shrink.call");
    done("shrink", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0x330, 0x267, 0x10A));
    state(window);
    step("regrow.call");
    done("regrow", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 0, 0, 0x410, 0x267, 0x10A));
#endif
    pump("pump.call");
    noisy = TRUE;
    step("frame.call");
    done("frame", (DWORD)SetWindowPos(window, NULL, BGI_FRAME_X, 65, 0, 0, 0x25));
    state(window);
    noisy = FALSE;
    step("show.call");
    done("show", (DWORD)ShowWindow(window, 1));
    state(window);
    noisy = TRUE;
    step("update.call");
    done("update", (DWORD)UpdateWindow(window));
    noisy = FALSE;
    pump("pump2.call");
    state(window);
    step("destroy.call");
    done("destroy", (DWORD)DestroyWindow(window));
    put(BGI_NAME ": end\r\n");
    ExitProcess(42);
}
