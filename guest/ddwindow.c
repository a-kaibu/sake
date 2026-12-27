/*
 * DirectDraw の排他の協調レベルと表示モードの切り替えが、協調レベルのウィンドウと画面の大きさに何をするかを書くゲスト。
 * 手続きへ来るメッセージ (guest/showlog.h)、各呼び出しの答えと最後のエラー、窓の長方形と様式、画面の大きさ、前面と焦点の窓を書く。
 *
 * 画面の大きさを替えるので CI の Windows の仮想機だけで動かす (人の使う PC では動かさない)。
 */
#define SHOWLOG_IME_VARIES
#define SHOWLOG_POS_FLAGS
#define SHOWLOG_MOUSE_VARIES
#include "showcall.h"
#include "ddraw.h"

IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI SetForegroundWindow(HWND hwnd);
IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

IMPORT void WINAPI Sleep(DWORD milliseconds);

#define SW_SHOW 5
#define WM_NCPAINT 0x85u
#define BLACK_BRUSH 4

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static DD *dd;
/* 投函されたメッセージと遅れて届くメッセージは実行ごとに順が変わるので、取り出す間は書かない。 */
static int quiet;

/* 描き直しの知らせと、大きさも位置も替えない WM_WINDOWPOSCHANGED は、届くかどうかが実行ごとに変わるので書かない。 */
static int varies(UINT msg, LPARAM lparam) {
    return msg == WM_NCPAINT || msg == WM_ERASEBKGND || (msg == WM_WINDOWPOSCHANGED && (((const DWORD *)lparam)[6] & 3) == 3);
}

static LRESULT CALLBACK heard(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return quiet || varies(msg, lparam) ? DefWindowProcA(hwnd, msg, wparam, lparam) : proc(hwnd, msg, wparam, lparam);
}

/* 溜まったメッセージを、何も書かずに処理する。遅れて届く分を待って、何度か取り出す。 */
static void drain(void) {
    MSG msg;
    int round, i;
    quiet = 1;
    for (round = 0; round < 10; round++) {
        SetLastError(0);
        for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
            DispatchMessageA(&msg);
        }
        Sleep(20);
    }
    quiet = 0;
}

static void state(void) {
    RECT client;
    DWORD got[7];
    DWORD i;
    got[0] = (DWORD)GetSystemMetrics(0);
    got[1] = (DWORD)GetSystemMetrics(1);
    got[2] = GetForegroundWindow() == window;
    got[3] = GetActiveWindow() == window;
    got[4] = GetFocus() == window;
    GetClientRect(window, &client);
    got[5] = (DWORD)client.right;
    got[6] = (DWORD)client.bottom;
    put(" screen");
    for (i = 0; i < 7; i++) {
        put(" ");
        put_hex(got[i]);
    }
    put("\r\n");
}

static void after(const char *name, HRESULT result) {
    done(name, (DWORD)result);
    state();
    drain();
    put("pumped\r\n");
    state();
}

static void level(const char *name, DWORD flags) {
    call(name);
    after(name, dd->vtbl->set_cooperative_level(dd, window, flags));
}

static void mode(const char *name, DWORD width, DWORD height, DWORD bits) {
    call(name);
    after(name, dd->vtbl->set_display_mode(dd, width, height, bits, 0, 0));
}

static void restore(const char *name) {
    call(name);
    after(name, dd->vtbl->restore_display_mode(dd));
}

/* 前の窓を壊してから、`name` の窓を作る (`shown` なら見せて前面に出す)。窓は一つだけにする。 */
static void open(const char *name, DWORD style, int shown) {
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    /* 窓を作るときに届くメッセージは、前面の移り方で変わるので書かない。 */
    quiet = 1;
    if (window != NULL) {
        DestroyWindow(window);
        drain();
        quiet = 1;
    }
    wc.style = 0;
    wc.proc = heard;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = NULL;
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = name;
    class_icon = wc.icon;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, name, name, style, 26, 26, 336, 279, NULL, NULL, module, NULL);
    if (shown) {
        ShowWindow(window, SW_SHOW);
        take_last_input();
        SetForegroundWindow(window);
    }
    drain();
}

static void create(void) {
    line("create", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL));
    if (dd == NULL) {
        ExitProcess(1);
    }
}

static void release(void) {
    call("release");
    done("release", (DWORD)dd->vtbl->release(dd));
    state();
    drain();
    put("pumped\r\n");
    state();
}

/* 排他にして表示モードを二度替え、戻して通常の協調レベルへ戻る。次に排他にして替えたまま放す。 */
static void toured(void) {
    create();
    mode("normal.mode", 640, 480, 16);
    level("exclusive", DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    mode("mode16", 640, 480, 16);
    mode("mode32", 800, 600, 32);
    restore("restored");
    level("normal", DDSCL_NORMAL);
    level("again", DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN);
    mode("again.mode", 640, 480, 32);
    release();
}

void entry(void) {
    static const DWORD STYLES[] = {0x00CF0000u, 0x80000000u};
    static const char *const NAMES[] = {"SakeOverlapped", "SakePopup"};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddwindow: start\r\n");
    SetCursorPos(500, 400);
    switched = 1;
    for (i = 0; i < 2; i++) {
        line("style", STYLES[i]);
        open(NAMES[i], STYLES[i], 1);
        state();
        toured();
    }
    line("style", 0);
    open("SakeHidden", 0x00CF0000u, 0);
    state();
    toured();
    put("ddwindow: end\r\n");
    ExitProcess(42);
}
