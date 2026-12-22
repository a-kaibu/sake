/*
 * 体験版 4025deebff58 (看護戦隊ナースレンジャー) の窓と同じ、隠れたメニューつきのポップアップを作り、SetWindowPos(HWND_NOTOPMOST、旗 0) で
 * 活性にして置く所まで (使えない入力欄の子がある)。guest/fullpop.h と guest/drawbar.c が共に使う。
 *
 * 手続きへ来るメッセージ (guest/showlog.h) と、それぞれの答えと最後のエラー (前に 1234 にする)、後のウィンドウとクライアントの
 * 長方形・様式・拡張様式と、画面の大きさを替えたならカーソルの位置を書く。
 */
#ifndef SAKE_GUEST_ZABOVE_H
#define SAKE_GUEST_ZABOVE_H

#include "out.h"
#include "user.h"
#define SHOWLOG_IME_VARIES
#define SHOWLOG_POS_FLAGS
#define SHOWLOG_MOUSE_VARIES
#include "showlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR item, LPCSTR text);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI GetCursorPos(POINT *point);

#define WS_TRIAL 0x82CB0000u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define HWND_NOTOPMOST ((HWND)-2)
#define SW_HIDE 0
#define SW_SHOW 5
#define BLACK_BRUSH 4

static HWND window;
/* 項目 40002 のあるサブメニュー。 */
static HMENU text_menu;
/* 画面の大きさを替えたか (替える前のカーソルの位置は、動かした人による)。 */
static int switched;

IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *text, int size);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);
static void above(const char *when) {
    HWND at = window;
    DWORD own, process;
    char name[80];
    GetWindowThreadProcessId(window, &own);
    put("above ");
    put(when);
    put("\r\n");
    while ((at = GetWindow(at, 3)) != NULL) {
        DWORD ex = (DWORD)GetWindowLongA(at, -20);
        if (ex & 8) {
            continue;
        }
        name[0] = 0;
        GetClassNameA(at, name, 80);
        GetWindowThreadProcessId(at, &process);
        put("    ");
        put(name);
        put_value(" own", process == own);
        put_value(" style", (DWORD)GetWindowLongA(at, -16));
        put_value(" ex", ex);
        put_value(" owned", GetWindow(at, 4) == window);
        put("\r\n");
    }
}

static void call(const char *name) {
    put(name);
    put(".call\r\n");
    SetLastError(MARK);
    depth++;
}

static void done(const char *name, DWORD result) {
    DWORD error = GetLastError();
    RECT got;
    POINT cursor;
    depth--;
    put_value(name, result);
    put_value(" error", error);
    put("\r\n");
    put(name);
    GetWindowRect(window, &got);
    put_rect(" window", &got);
    GetClientRect(window, &got);
    put_rect(" client", &got);
    put_value(" style", (DWORD)GetWindowLongA(window, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(window, GWL_EXSTYLE));
    if (switched) {
        GetCursorPos(&cursor);
        put_value(" cursor", (DWORD)cursor.x);
        put(",");
        put_hex((DWORD)cursor.y);
    }
    put("\r\n");
}

static void pump(void) {
    MSG msg;
    int i;
    /* 取り出す間に最後のエラーが変わるかは問わない。 */
    SetLastError(0);
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, 1); i++) {
        if (msg.message < 0xC000u && msg.message != WM_COMPOSED && msg.hwnd == window && !MOUSE_VARIES(msg.message)) {
            put_value("peek", msg.message);
            put("\r\n");
        }
        depth++;
        DispatchMessageA(&msg);
        depth--;
    }
}

/* メニュー `bar` に、項目 `text` だけのサブメニュー `name` を足す。 */
static HMENU add_popup(HMENU bar, const char *name, const char *text, UINT id) {
    HMENU popup = CreatePopupMenu();
    AppendMenuA(popup, 0, id, text);
    AppendMenuA(bar, 0x10, (UINT_PTR)popup, name);
    return popup;
}

/* 使えない入力欄の子がある隠れたメニューつきのポップアップを作り、置く。 */
static void open_popup(void) {
    HMENU bar;
    HINSTANCE module;
    WNDCLASSA wc;
    HWND edit;
    module = GetModuleHandleA(NULL);
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 4;
    wc.instance = module;
    class_icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.icon = class_icon;
    wc.cursor = NULL;
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeFullPop";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    /* 画面の値の、プロセスで最初の準備を先に済ませる。 */
    GetSystemMetrics(0);
    bar = CreateMenu();
    add_popup(bar, "System", "Exit", 40001);
    text_menu = add_popup(bar, "Text", "Fast", 40002);
    add_popup(bar, "Help", "About", 40003);
    window = CreateWindowExA(0, "SakeFullPop", "SakeFullPop", WS_TRIAL, 0, 0, 320, 258, NULL, bar, module, NULL);
    above("created");
    call("place");
    done("place", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 104, 54, 816, 659, 0));
    above("placed");
#ifdef PUMPED
    pump();
    above("pumped");
#endif
#ifndef NO_EDIT
    edit = CreateWindowExA(0, "edit", NULL, 0x40010000u, 0x11A, 0x108, 0xEC, 0x14, window, (HMENU)0x64, module, NULL);
    above("edit");
    ShowWindow(edit, SW_HIDE);
    EnableWindow(edit, FALSE);
#endif
    (void)edit;
    above("open");
}

#endif
