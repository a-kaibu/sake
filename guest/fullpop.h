/*
 * 隠れたメニューつきのウィンドウを 800x600 の全画面のポップアップにする所まで (guest/fullpop.c と guest/fulldraw.c が共に使う)。
 *
 * 体験版 4025deebff58 (看護戦隊ナースレンジャー) は、SetWindowPos(HWND_NOTOPMOST、旗 0) で活性にした隠れたウィンドウ (使えない
 * 入力欄の子がある) を、ChangeDisplaySettingsA(DEVMODEA {dmSize 0x9C、dmFields DM_PELSWIDTH | DM_PELSHEIGHT、800x600},
 * CDS_FULLSCREEN) の後に SetWindowLongA(GWL_STYLE) で枠の無い 0x86000000 にし、SetWindowPos(HWND_TOPMOST、0,0,806,606、旗 0) で
 * 動かし、SetMenu(NULL) でメニューを外し、ShowWindow(SW_HIDE) の後で見せる。同じ順に呼ぶ。
 *
 * 手続きへ来るメッセージ (guest/showlog.h) と、それぞれの答えと最後のエラー (前に 1234 にする)、後のウィンドウとクライアントの
 * 長方形・様式・拡張様式・カーソルの位置を書く。替えた画面の大きさは、CDS_FULLSCREEN なのでプロセスが終わると戻る。
 *
 * 画面の大きさを替えるので CI の Windows の仮想機だけで動かす (人の使う PC では動かさない)。
 */
#ifndef SAKE_GUEST_FULLPOP_H
#define SAKE_GUEST_FULLPOP_H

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
IMPORT LONG WINAPI ChangeDisplaySettingsA(void *mode, DWORD flags);
IMPORT BOOL WINAPI GetCursorPos(POINT *point);

#define WS_TRIAL 0x82CB0000u
#define WS_FULL 0x86000000u
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define HWND_TOPMOST ((HWND)-1)
#define HWND_NOTOPMOST ((HWND)-2)
#define CDS_FULLSCREEN 4u
#define SW_HIDE 0
#define SW_SHOW 5
#define BLACK_BRUSH 4

static HWND window;
/* 画面の大きさを替えたか (替える前のカーソルの位置は、動かした人による)。 */
static int switched;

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
static void add_popup(HMENU bar, const char *name, const char *text, UINT id) {
    HMENU popup = CreatePopupMenu();
    AppendMenuA(popup, 0, id, text);
    AppendMenuA(bar, 0x10, (UINT_PTR)popup, name);
}

/* 全画面のポップアップにして、隠したままにする。 */
static void go_full(void) {
    HMENU bar;
    HINSTANCE module;
    WNDCLASSA wc;
    HWND edit;
    unsigned char mode[0x9C];
    unsigned int i;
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
    add_popup(bar, "Text", "Fast", 40002);
    add_popup(bar, "Help", "About", 40003);
    window = CreateWindowExA(0, "SakeFullPop", "SakeFullPop", WS_TRIAL, 0, 0, 320, 258, NULL, bar, module, NULL);
    call("place");
    done("place", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 104, 54, 816, 659, 0));
    edit = CreateWindowExA(0, "edit", NULL, 0x40010000u, 0x11A, 0x108, 0xEC, 0x14, window, (HMENU)0x64, module, NULL);
    ShowWindow(edit, SW_HIDE);
    EnableWindow(edit, FALSE);

    for (i = 0; i < sizeof mode; i++) {
        mode[i] = 0;
    }
    *(unsigned short *)(mode + 36) = sizeof mode;
    *(DWORD *)(mode + 40) = 0x00180000u;
    *(DWORD *)(mode + 108) = 800;
    *(DWORD *)(mode + 112) = 600;
    call("display");
    switched = 1;
    done("display", (DWORD)ChangeDisplaySettingsA(mode, CDS_FULLSCREEN));
    call("style");
    done("style", (DWORD)SetWindowLongA(window, GWL_STYLE, (LONG)WS_FULL));
    call("topmost");
    done("topmost", (DWORD)SetWindowPos(window, HWND_TOPMOST, 0, 0, 806, 606, 0));
    call("menu");
    done("menu", (DWORD)SetMenu(window, NULL));
    call("hide");
    done("hide", (DWORD)ShowWindow(window, SW_HIDE));
}

#endif
