/*
 * スレッドの最上位のウィンドウの列挙と、その並び (Z 順) の縦断シナリオ (user32 の EnumThreadWindows)。体験版 9ecf (吉里吉里2) は、
 * 説明の小窓を出すときに、活性のウィンドウが自分のスレッドのものかを EnumThreadWindows で確かめる。
 *
 * - 並び: VCL と同じ持ち主とフォーム、持ち主の無い小窓、最前面のフォームを作り、見せ、前へ出し、壊すごとに、来たウィンドウを
 *   来た順に名前で書く。名前をつけていないものはクラスの名前で書く。文字の入力の設定で在ったり無かったりする MSCTFIME UI は書かない。
 * - 答え: 呼び返しが 0 を返すとき、最後に 1 でない値を返すとき、呼び返しが最後のエラーを替えるとき、ウィンドウの無いスレッド、
 *   別のスレッド、終わったスレッド、無い番号。
 * - 呼び返しが、次に来るはずのウィンドウを壊すとき。
 *
 * 各行の前に最後のエラーを 1234 にする。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef BOOL(CALLBACK *WNDENUMPROC)(HWND, LPARAM);

IMPORT BOOL WINAPI EnumThreadWindows(DWORD thread, WNDENUMPROC proc, LPARAM data);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *name, int max);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT int WINAPI GetSystemMetrics(int index);

#define MARK 1234u
#define WS_POPUP 0x80000000u
#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define WS_EX_TOPMOST 8u
#define WS_APPLICATION 0x84CA0000u
#define WS_FORM 0x06CA0000u
#define WS_EX_FORM 0x00010000u
/* SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE | SWP_FRAMECHANGED と、SWP_NOOWNERZORDER を足したもの。 */
#define SWP_REFRAME 0x33u
#define SWP_REFRAME_ALONE 0x233u
/* SWP_NOSIZE | SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_SHOWWINDOW。 */
#define SWP_SHOW_QUIET 0x57u
#define SLOTS 12

static HINSTANCE module;
static HWND windows[SLOTS];
static const char *names[SLOTS];
static HANDLE made;
static HANDLE leave;
static int visits;
static int stop_at;
static BOOL going;
static HWND victim;

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_name(HWND hwnd) {
    char name[64];
    int i;
    for (i = 0; i < SLOTS; i++) {
        if (windows[i] != NULL && windows[i] == hwnd) {
            put(names[i]);
            return;
        }
    }
    put("(");
    if (GetClassNameA(hwnd, name, sizeof name) == 0) {
        name[0] = 0;
    }
    put(name);
    put(")");
}

/* 文字の入力の設定で在ったり無かったりする、入力方式のウィンドウか。 */
static BOOL depends_on_input(HWND hwnd) {
    static const char expected[] = "MSCTFIME UI";
    char name[64];
    int i;
    if (GetClassNameA(hwnd, name, sizeof name) != sizeof expected - 1) {
        return FALSE;
    }
    for (i = 0; i < (int)sizeof expected; i++) {
        if (name[i] != expected[i]) {
            return FALSE;
        }
    }
    return TRUE;
}

static BOOL CALLBACK visit(HWND hwnd, LPARAM data) {
    if (depends_on_input(hwnd)) {
        return going;
    }
    visits++;
    put(" ");
    put_name(hwnd);
    if (data != 7) {
        put(" data=");
        put_hex((DWORD)data);
    }
    if (victim != NULL && victim != hwnd) {
        DestroyWindow(victim);
        victim = NULL;
    }
    SetLastError(MARK);
    return visits == stop_at ? FALSE : going;
}

static BOOL CALLBACK spoil(HWND hwnd, LPARAM data) {
    (void)hwnd;
    (void)data;
    SetLastError(55);
    return TRUE;
}

static void ask(const char *name, DWORD thread, WNDENUMPROC proc) {
    BOOL answer;
    DWORD error;
    visits = 0;
    put(name);
    put(":");
    SetLastError(MARK);
    answer = EnumThreadWindows(thread, proc, 7);
    error = GetLastError();
    put(" answer=");
    put_hex((DWORD)answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void order(const char *name) {
    ask(name, GetCurrentThreadId(), visit);
}

static HWND make(int slot, const char *name, DWORD ex_style, DWORD style, int size, HWND owner) {
    names[slot] = name;
    windows[slot] = CreateWindowExA(ex_style, "SakeEnumThread", name, style, 40, 40, size, size, owner, NULL, module, NULL);
    return windows[slot];
}

static void drain(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
}

static DWORD WINAPI maker(LPVOID parameter) {
    if (parameter != NULL) {
        make(10, "far", 0, WS_POPUP, 10, NULL);
    }
    SetEvent(made);
    WaitForSingleObject(leave, INFINITE);
    if (parameter != NULL) {
        DestroyWindow(windows[10]);
        windows[10] = NULL;
    }
    return 0;
}

static void other(const char *name, LPVOID parameter, const char *after) {
    DWORD id;
    HANDLE thread;
    made = CreateEventA(NULL, TRUE, FALSE, NULL);
    leave = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, maker, parameter, 0, &id);
    WaitForSingleObject(made, INFINITE);
    ask(name, id, visit);
    SetEvent(leave);
    WaitForSingleObject(thread, INFINITE);
    ask(after, id, visit);
    CloseHandle(thread);
    CloseHandle(made);
    CloseHandle(leave);
}

static void reframe(const char *name, HWND hwnd, UINT flags) {
    SetWindowPos(hwnd, NULL, 0, 0, 0, 0, flags);
    order(name);
}

static void destroy(const char *name, int slot) {
    DestroyWindow(windows[slot]);
    windows[slot] = NULL;
    order(name);
}

/* 隠れたままの、持ち主のあるものとないもの。 */
static void hidden(void) {
    HWND first;
    HWND owned;
    first = make(0, "first", 0, WS_POPUP, 10, NULL);
    order("hidden.first");
    make(1, "loose", 0, WS_POPUP, 10, NULL);
    order("hidden.loose");
    owned = make(2, "owned", 0, WS_POPUP, 10, first);
    order("hidden.owned");
    make(3, "nested", 0, WS_POPUP, 10, owned);
    order("hidden.nested");
    make(4, "second", 0, WS_POPUP, 10, first);
    order("hidden.second");
    make(5, "child", 0, WS_CHILD, 5, first);
    order("hidden.child");
    make(6, "top", WS_EX_TOPMOST, WS_FORM, 300, NULL);
    order("hidden.top");
    make(7, "late", 0, WS_POPUP, 10, NULL);
    order("hidden.late");
    reframe("hidden.raise.loose", windows[1], SWP_REFRAME);
    reframe("hidden.raise.nested", windows[3], SWP_REFRAME);
    reframe("hidden.raise.loose.again", windows[1], SWP_REFRAME);
    reframe("hidden.raise.owned", windows[2], SWP_REFRAME);
    reframe("hidden.raise.late", windows[7], SWP_REFRAME);
    reframe("hidden.raise.first", windows[0], SWP_REFRAME);
    reframe("hidden.raise.late.again", windows[7], SWP_REFRAME);
    reframe("hidden.alone.nested", windows[3], SWP_REFRAME_ALONE);
    reframe("hidden.alone.first", windows[0], SWP_REFRAME_ALONE);
    reframe("hidden.alone.loose", windows[1], SWP_REFRAME_ALONE);
    reframe("hidden.raise.second", windows[4], SWP_REFRAME);
    /* 答え。 */
    stop_at = 2;
    order("stop");
    stop_at = 0;
    going = 7;
    order("last.seven");
    going = -1;
    order("last.minus");
    going = TRUE;
    ask("spoil", GetCurrentThreadId(), spoil);
    victim = windows[7];
    order("destroying");
    if (victim == NULL) {
        windows[7] = NULL;
    }
    destroy("destroy.loose", 1);
    destroy("destroy.second", 4);
    destroy("destroy.nested", 3);
    destroy("destroy.first", 0);
    windows[2] = windows[5] = NULL;
    destroy("destroy.top", 6);
}

/* 体験版 9ecf と同じ、大きさの無い見える持ち主と、見えるフォームと、隠れた小窓。 */
static void shown(void) {
    HWND application;
    HWND form;
    application = make(0, "application", 0, WS_APPLICATION, 0, NULL);
    make(1, "hint", 0x80u, 0x84000000u, 0, NULL);
    make(2, "panel", 0, WS_FORM, 200, application);
    form = make(3, "form", WS_EX_FORM, WS_FORM, 300, application);
    order("shown.made");
    SetWindowPos(application, NULL, 0, 0, 0, 0, SWP_SHOW_QUIET);
    order("shown.application");
    ShowWindow(form, 1);
    drain();
    order("shown.form");
    make(4, "tip", 0x80u, 0x84000000u, 0, NULL);
    order("shown.tip");
}

void entry(void) {
    WNDCLASSA wc = {0, window_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeEnumThread"};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("enumthread: start\r\n");
    going = TRUE;
    SetCursorPos(5, 5);
    module = GetModuleHandleA(NULL);
    wc.instance = module;
    /* 画面の大きさの準備を済ませてから、ウィンドウの無いスレッドを尋ねる。 */
    GetSystemMetrics(0);
    order("none");
    RegisterClassA(&wc);
    ask("bogus", 0x7FFFFFF1u, visit);
    other("other.bare", NULL, "other.bare.ended");
    other("other.window", &made, "other.window.ended");
    hidden();
    shown();
    put("enumthread: end\r\n");
    ExitProcess(42);
}
