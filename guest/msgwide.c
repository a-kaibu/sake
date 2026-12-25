/*
 * W 版のメッセージの関数の縦断シナリオ (user32 の SendMessageW・PostMessageW・PostThreadMessageW・PeekMessageW・GetMessageW・
 * DispatchMessageW・RegisterWindowMessageW・FindWindowW)。体験版 47d8 (BGI) と 9e38 が、W のクラスのウィンドウで使う。
 *
 * W のクラスのウィンドウと A のクラスのウィンドウを一つずつ隠したまま作り、文字を運ばないメッセージを送り、積み、取り出し、配る。
 * ウィンドウは種類 (wide・ansi・none) だけを書き、ハンドルと登録した番号は書かない。最後のエラーは呼ぶ前に 1234 にする。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"
#include "userw.h"

IMPORT HINSTANCE WINAPI GetModuleHandleW(LPCWSTR name);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PostThreadMessageW(DWORD thread, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI PeekMessageW(MSG *msg, HWND hwnd, UINT first, UINT last, UINT remove);
IMPORT int WINAPI GetMessageW(MSG *msg, HWND hwnd, UINT first, UINT last);
IMPORT LRESULT WINAPI DispatchMessageW(const MSG *msg);
IMPORT UINT WINAPI RegisterWindowMessageW(LPCWSTR name);
IMPORT UINT WINAPI RegisterWindowMessageA(LPCSTR name);
IMPORT HWND WINAPI FindWindowW(LPCWSTR class_name, LPCWSTR title);
IMPORT BOOL WINAPI TranslateMessage(const MSG *msg);

#define MARK 1234u
#define USER_FIRST 0x0400u
#define USER_LAST 0x040Fu
#define WM_KEYDOWN 0x0100u
#define WM_CHAR 0x0102u
#define THREAD_ONLY ((HWND)-1)

static HWND wide;
static HWND ansi;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_window(const char *name, HWND hwnd) {
    put(name);
    put(hwnd == NULL ? "=none" : (hwnd == wide ? "=wide" : (hwnd == ansi ? "=ansi" : "=other")));
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put_value(name, value);
    put_value(" error", error);
    put("\r\n");
}

static BOOL own(UINT msg) {
    return (msg >= USER_FIRST && msg <= USER_LAST) || msg == WM_KEYDOWN || msg == WM_CHAR;
}

static LRESULT answer(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    put("  ");
    put(name);
    put_window(" hwnd", hwnd);
    put_value(" msg", msg);
    put_value(" wparam", wparam);
    put_value(" lparam", (DWORD)lparam);
    put_value(" error", error);
    put("\r\n");
    SetLastError(error);
    return (LRESULT)(wparam + 0x100u);
}

static LRESULT CALLBACK wide_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return own(msg) ? answer("wide_proc", hwnd, msg, wparam, lparam) : DefWindowProcW(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK ansi_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return own(msg) ? answer("ansi_proc", hwnd, msg, wparam, lparam) : DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_msg(const MSG *msg) {
    put_window("  msg hwnd", msg->hwnd);
    put_value(" message", msg->message);
    put_value(" wparam", msg->wparam);
    put_value(" lparam", (DWORD)msg->lparam);
    put("\r\n");
}

static void clear(MSG *msg) {
    msg->hwnd = NULL;
    msg->message = 0;
    msg->wparam = 0;
    msg->lparam = 0;
}

static BOOL peek(const char *name, MSG *msg, HWND hwnd, UINT first, UINT last, UINT flags) {
    BOOL got;
    clear(msg);
    SetLastError(MARK);
    got = PeekMessageW(msg, hwnd, first, last, flags);
    result(name, (DWORD)got);
    if (got) {
        put_msg(msg);
    }
    return got;
}

static void get(const char *name, MSG *msg, HWND hwnd) {
    int got;
    clear(msg);
    SetLastError(MARK);
    got = GetMessageW(msg, hwnd, USER_FIRST, USER_LAST);
    result(name, (DWORD)got);
    put_msg(msg);
}

static void dispatch(const char *name, const MSG *msg) {
    LRESULT got;
    SetLastError(MARK);
    got = DispatchMessageW(msg);
    result(name, (DWORD)got);
}

static void find(const char *name, LPCWSTR class_name, LPCWSTR title) {
    HWND got;
    DWORD error;
    SetLastError(MARK);
    got = FindWindowW(class_name, title);
    error = GetLastError();
    put_window(name, got);
    put_value(" error", error);
    put("\r\n");
}

static void create(void) {
    WNDCLASSEXW w;
    WNDCLASSA a;
    w.size = sizeof(w);
    w.style = 0;
    w.proc = wide_proc;
    w.class_extra = 0;
    w.window_extra = 0;
    w.instance = GetModuleHandleW(NULL);
    w.icon = NULL;
    w.cursor = NULL;
    w.background = NULL;
    w.menu_name = NULL;
    w.class_name = L"SakeMsgWide";
    w.icon_small = NULL;
    RegisterClassExW(&w);
    a.style = 0;
    a.proc = ansi_proc;
    a.class_extra = 0;
    a.window_extra = 0;
    a.instance = w.instance;
    a.icon = NULL;
    a.cursor = NULL;
    a.background = NULL;
    a.menu_name = NULL;
    a.class_name = "SakeMsgAnsi";
    RegisterClassA(&a);
    wide = CreateWindowExW(0, L"SakeMsgWide", L"Sake \x30AF\x30C0\x30F3 Wide", WS_POPUP, 0, 0, 100, 100, NULL, NULL, w.instance, NULL);
    ansi = CreateWindowExA(0, "SakeMsgAnsi", "Sake Ansi", WS_POPUP, 0, 0, 100, 100, NULL, NULL, w.instance, NULL);
}

static void names(void) {
    UINT first;
    SetLastError(MARK);
    first = RegisterWindowMessageW(L"SakeMsgWide Message");
    result("register.range", first >= 0xC000u && first <= 0xFFFFu);
    SetLastError(MARK);
    result("register.again", RegisterWindowMessageW(L"SakeMsgWide Message") == first);
    SetLastError(MARK);
    result("register.fold", RegisterWindowMessageW(L"SAKEMSGWIDE message") == first);
    SetLastError(MARK);
    result("register.ansi", RegisterWindowMessageA("SakeMsgWide Message") == first);
    SetLastError(MARK);
    result("register.other", RegisterWindowMessageW(L"SakeMsgWide Other") != first);
    SetLastError(MARK);
    result("register.empty", RegisterWindowMessageW(L""));
    find("find.class", L"SakeMsgWide", NULL);
    find("find.class_fold", L"sakemsgWIDE", NULL);
    find("find.class_ansi", L"SakeMsgAnsi", NULL);
    find("find.both", L"SakeMsgWide", L"Sake \x30AF\x30C0\x30F3 Wide");
    find("find.title", NULL, L"Sake \x30AF\x30C0\x30F3 Wide");
    find("find.title_fold", NULL, L"sake \x30AF\x30C0\x30F3 WIDE");
    find("find.title_ansi", NULL, L"Sake Ansi");
    find("find.other_title", L"SakeMsgWide", L"Sake Ansi");
    find("find.no_class", L"SakeMsgNowhere", NULL);
}

static void send(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT got;
    SetLastError(MARK);
    got = SendMessageW(hwnd, msg, wparam, lparam);
    result(name, (DWORD)got);
}

static void post(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    BOOL got;
    SetLastError(MARK);
    got = PostMessageW(hwnd, msg, wparam, lparam);
    result(name, (DWORD)got);
}

static void keys(void) {
    MSG msg;
    post("post.key", wide, WM_KEYDOWN, 0x41u, 0x001E0001);
    if (peek("peek.key", &msg, wide, WM_KEYDOWN, WM_KEYDOWN, PM_REMOVE)) {
        SetLastError(MARK);
        result("translate.key", (DWORD)TranslateMessage(&msg));
        dispatch("dispatch.key", &msg);
    }
    if (peek("peek.char", &msg, wide, WM_CHAR, WM_CHAR, PM_REMOVE)) {
        dispatch("dispatch.char", &msg);
    }
}

void entry(void) {
    MSG msg;
    HWND gone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("msgwide: start\r\n");
    create();
    put_window("made", wide);
    put_window(" made", ansi);
    put("\r\n");
    names();
    send("send.wide", wide, 0x0401u, 1u, 2);
    send("send.ansi", ansi, 0x0402u, 3u, 4);
    send("send.null", NULL, 0x0403u, 5u, 6);
    post("post.wide", wide, 0x0404u, 7u, 8);
    post("post.ansi", ansi, 0x0405u, 9u, 10);
    post("post.null", NULL, 0x0406u, 11u, 12);
    SetLastError(MARK);
    result("post.thread", (DWORD)PostThreadMessageW(GetCurrentThreadId(), 0x0407u, 13u, 14));
    SetLastError(MARK);
    result("post.no_thread", (DWORD)PostThreadMessageW(0u, 0x0408u, 15u, 16));
    peek("peek.kept", &msg, NULL, USER_FIRST, USER_LAST, 0u);
    peek("peek.ansi", &msg, ansi, USER_FIRST, USER_LAST, PM_REMOVE);
    dispatch("dispatch.ansi", &msg);
    get("get.wide", &msg, NULL);
    dispatch("dispatch.wide", &msg);
    peek("peek.thread", &msg, THREAD_ONLY, USER_FIRST, USER_LAST, PM_REMOVE);
    dispatch("dispatch.thread", &msg);
    get("get.thread", &msg, NULL);
    peek("peek.empty", &msg, NULL, USER_FIRST, USER_LAST, PM_REMOVE);
    keys();
    PostQuitMessage(7);
    get("get.quit", &msg, NULL);
    gone = wide;
    DestroyWindow(ansi);
    DestroyWindow(wide);
    send("send.gone", gone, 0x0409u, 17u, 18);
    post("post.gone", gone, 0x040Au, 19u, 20);
    peek("peek.gone", &msg, gone, USER_FIRST, USER_LAST, PM_REMOVE);
    msg.hwnd = gone;
    msg.message = 0x040Bu;
    dispatch("dispatch.gone", &msg);
    put("msgwide: end\r\n");
    ExitProcess(42);
}
