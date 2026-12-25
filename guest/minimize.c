/*
 * 枠つきの重なるウィンドウを最小化して戻す縦断シナリオ (user32 の ShowWindow の SW_MINIMIZE・SW_SHOWMINIMIZED・SW_SHOWMINNOACTIVE・
 * SW_RESTORE と、OpenIcon・CloseWindow と、最小化の前後と間に子を動かす MoveWindow (16 ビットの SkiFree は WM_SIZE で成績の小窓を動かす) と、タスクバーが投函する WM_SYSCOMMAND の SC_RESTORE)。16 ビットの SkiFree は、Esc で SW_MINIMIZE を呼び、戻すと続きから遊べる。
 *
 * 子のある WS_OVERLAPPEDWINDOW のウィンドウを見せ、一度最小化して戻して前面にしてから (見せただけでは、起動した側の都合で前面にならないことが
 * ある)、一つずつ呼んで、届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。最後のエラーは、他のプロセスが題名を読みに来る度に変わるので書かない。
 */
#include "winlog.h"

typedef struct {
    UINT length;
    UINT flags;
    UINT show;
    POINT least;
    POINT most;
    RECT normal;
} PLACEMENT;

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI OpenIcon(HWND hwnd);
IMPORT BOOL WINAPI CloseWindow(HWND hwnd);
IMPORT BOOL WINAPI IsIconic(HWND hwnd);
IMPORT BOOL WINAPI GetWindowPlacement(HWND hwnd, PLACEMENT *placement);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

#define SW_SHOWNORMAL 1
#define SW_SHOWMINIMIZED 2
#define SW_SHOW 5
#define SW_MINIMIZE 6
#define SW_SHOWMINNOACTIVE 7
#define SW_RESTORE 9

static HINSTANCE module;
static HWND win;
static HWND child;

static void placed(const char *name) {
    PLACEMENT placement;
    placement.length = sizeof placement;
    put_value(name, (DWORD)GetWindowPlacement(win, &placement));
    put_value(" flags", placement.flags);
    put_value(" show", placement.show);
    put_four(" least", placement.least.x, placement.least.y, placement.most.x, placement.most.y);
    put_rect(" normal", &placement.normal);
    put("\r\n");
}

static void state(const char *name) {
    put_family(name, win);
    put_family(" child", child);
    put_value(" iconic", (DWORD)IsIconic(win));
    put_window(" active", GetActiveWindow());
    put_window(" focus", GetFocus());
    put_value(" front", GetForegroundWindow() == win);
    placed(" placed");
}

static void show(const char *name, int command) {
    call_begin(name);
    call_end(name, (DWORD)ShowWindow(win, command));
    state(name);
    drain();
    state(" later");
}

/* 子を (x, 0) へ動かす (大きさは同じ)。 */
static void moved(const char *name, int x) {
    call_begin(name);
    call_end(name, (DWORD)MoveWindow(child, x, 0, 90, 60, TRUE));
    state(name);
    drain();
    state(" later");
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("minimize: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeMinimized";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    win = CreateWindowExA(0, "SakeMinimized", "SakeMinimized", 0x02CF0000u, 100, 60, 400, 300, NULL, NULL, module, NULL);
    watch(0, win, "win");
    child = CreateWindowExA(0, "SakeMinimized", NULL, 0x40000000u, 250, 0, 90, 60, win, (HMENU)7, module, NULL);
    watch(1, child, "child");
    ShowWindow(win, SW_SHOW);
    ShowWindow(child, SW_SHOW);
    UpdateWindow(win);
    placed("first");
    ShowWindow(win, SW_MINIMIZE);
    ShowWindow(win, SW_RESTORE);
    UpdateWindow(win);
    drain();
    logging = 1;
    watched_by_others = 1;
    state("shown");
    show("minimize", SW_MINIMIZE);
    show("minimize.again", SW_MINIMIZE);
    show("restore", SW_RESTORE);
    show("minimized", SW_SHOWMINIMIZED);
    show("normal", SW_SHOWNORMAL);
    show("inactive", SW_SHOWMINNOACTIVE);
    show("show", SW_SHOW);
    call_begin("open");
    call_end("open", (DWORD)OpenIcon(win));
    state("open");
    drain();
    call_begin("open.again");
    call_end("open.again", (DWORD)OpenIcon(win));
    drain();
    show("command.minimize", SW_MINIMIZE);
    call_begin("command");
    call_end("command", (DWORD)SendMessageA(win, 0x0112u, 0xF120u, 0));
    state("command");
    drain();
    moved("child.shown", 200);
    show("child.minimize", SW_MINIMIZE);
    moved("child.minimized", -90);
    show("child.restore", SW_RESTORE);
    moved("child.back", 250);
    call_begin("close");
    call_end("close", (DWORD)CloseWindow(win));
    state("close");
    drain();
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(win));
    drain();
    put("minimize: end\r\n");
    ExitProcess(42);
}
