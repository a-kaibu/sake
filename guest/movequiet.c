/*
 * 体験版 113f の、大きさを変えられる枠つきのウィンドウの動かし方の縦断シナリオ (user32 の MoveWindow・SetWindowPos)。
 *
 * クラスは CS_VREDRAW | CS_HREDRAW と黒いブラシ、様式は 0x02CF0000 (WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN)。隠れたまま画面より大きく
 * 作り、SetWindowPos(NULL, 0x33) で枠を変え、MoveWindow で縮め、画面より大きい長方形へ動かし、WM_SIZE の中で描き直しを求めない
 * MoveWindow を呼び、見せてから SetWindowPos(HWND_NOTOPMOST と HWND_TOP、0x233) を呼ぶ。
 *
 * - hidden.*: 隠れたウィンドウ。描き直しを求める・求めない、違う長方形・同じ長方形・追える大きさより大きい・小さい。
 * - limits.*: WM_GETMINMAXINFO で追える大きさの範囲を書き換える手続き。
 * - nested.*: WM_SIZE の中で描き直しを求めない MoveWindow を呼ぶ手続き。
 * - visible.*: 見せる途中と、見せた後。
 */
#include "winlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);

#define WS_TRIAL 0x02CF0000u
#define BLACK_BRUSH 4
#define CS_REDRAW 3u
#define SWP_REFRAME 0x33u
#define SWP_REFRAME_KEEP_OWNER 0x233u
#define SW_SHOW 5
#define LEFT (-448)
#define TOP (-180)

/* WM_GETMINMAXINFO で書く追える大きさ (0 なら書かない)。 */
static int limit_low;
static int limit_high;
/* WM_SIZE の中で動かす大きさ (0 なら動かさない)。 */
static int nest_width;
static int nest_height;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    if (unlogged(msg, lparam)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    if (msg == WM_GETMINMAXINFO && limit_low != 0) {
        int *info = (int *)lparam;
        info[6] = limit_low;
        info[7] = limit_low;
        info[8] = limit_high;
        info[9] = limit_high;
    }
    if (msg == WM_SIZE && nest_width != 0) {
        call_begin("nested");
        call_end("nested", (DWORD)MoveWindow(hwnd, LEFT, TOP, nest_width, nest_height, FALSE));
    }
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

static HWND window;

static void move(const char *name, int left, int top, int width, int height, BOOL repaint) {
    call_begin(name);
    call_end(name, (DWORD)MoveWindow(window, left, top, width, height, repaint));
    put_family(name, window);
}

static void place(const char *name, HWND after, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(window, after, 0, 0, 0, 0, flags));
    put_family(name, window);
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("movequiet: start\r\n");
    /* ウィンドウの外に置いて、マウスのメッセージを来させない。 */
    SetCursorPos(1000, 700);
    wc.style = CS_REDRAW;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeMoveQuiet";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    name_next(0, "window");
    window = CreateWindowExA(0, "SakeMoveQuiet", "SakeMoveQuiet", WS_TRIAL, LEFT, TOP, 0x790, 0x45F, NULL, NULL, wc.instance, NULL);
    logging = 1;
    put_family("created", window);
    place("hidden.frame", NULL, SWP_REFRAME);

    move("hidden.quiet", LEFT, TOP, 0x410, 0x267, FALSE);
    move("hidden.quiet.same", LEFT, TOP, 0x410, 0x267, FALSE);
    move("hidden.same", LEFT, TOP, 0x410, 0x267, TRUE);
    move("hidden.quiet.moved", 20, 30, 0x410, 0x267, FALSE);
    move("hidden.moved", LEFT, TOP, 0x410, 0x267, TRUE);
    move("hidden.over", LEFT, TOP, 0x565, 0x327, TRUE);
    move("hidden.over.again", LEFT, TOP, 0x565, 0x327, TRUE);
    move("hidden.quiet.over.again", LEFT, TOP, 0x565, 0x327, FALSE);
    move("hidden.quiet.wide", 10, 10, 0x565, 0x120, FALSE);
    move("hidden.quiet.over", LEFT, TOP, 0x565, 0x327, FALSE);
    move("hidden.under", LEFT, TOP, 10, 10, TRUE);
    move("hidden.under.again", LEFT, TOP, 10, 10, FALSE);
    move("hidden.negative", LEFT, TOP, -5, -5, TRUE);

    limit_low = 300;
    limit_high = 500;
    move("limits.over", LEFT, TOP, 0x410, 0x267, TRUE);
    move("limits.over.again", LEFT, TOP, 0x410, 0x267, FALSE);
    move("limits.under", LEFT, TOP, 200, 200, FALSE);
    move("limits.within", LEFT, TOP, 400, 350, TRUE);
    limit_low = 10;
    move("limits.flat", LEFT, TOP, 300, 30, TRUE);
    move("limits.flatter", LEFT, TOP, 300, 20, TRUE);
    move("limits.flat.moved", 20, 30, 300, 25, TRUE);
    move("limits.tiny", 20, 30, 10, 10, TRUE);
    move("limits.narrow", 20, 30, 25, 100, TRUE);
    limit_low = 60;
    move("limits.low", 20, 30, 10, 10, TRUE);
    limit_low = 0;

    nest_width = 0x410;
    nest_height = 0x267;
    move("nested.changed", LEFT, TOP, 0x565, 0x327, TRUE);
    move("nested.same", LEFT, TOP, 0x410, 0x267, TRUE);
    move("nested.again", LEFT, TOP, 0x565, 0x327, TRUE);

    place("hidden.notopmost", (HWND)-2, SWP_REFRAME_KEEP_OWNER);
    place("hidden.top", NULL, SWP_REFRAME_KEEP_OWNER);

    watched_by_others = 1;
    call_begin("visible.show");
    call_end("visible.show", (DWORD)ShowWindow(window, SW_SHOW));
    put_family("visible.show", window);
    drain();
    place("visible.notopmost", (HWND)-2, SWP_REFRAME_KEEP_OWNER);
    drain();
    place("visible.top", NULL, SWP_REFRAME_KEEP_OWNER);
    drain();
    move("visible.quiet.same", LEFT, TOP, 0x410, 0x267, FALSE);
    move("visible.same", LEFT, TOP, 0x410, 0x267, TRUE);
    drain();
    logging = 0;
    put_value("destroy", (DWORD)DestroyWindow(window));
    put("\r\n");
    put("movequiet: end\r\n");
    ExitProcess(42);
}
