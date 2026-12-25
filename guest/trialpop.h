/*
 * 体験版 4025deebff58 (看護戦隊ナースレンジャー) の窓と同じ、隠れたメニューつきのポップアップを作り、SetWindowPos(HWND_NOTOPMOST、旗 0) で
 * 活性にして置く所まで (使えない入力欄の子がある)。guest/fullpop.h と guest/drawbar.c が共に使う。
 *
 * 書くものは guest/showcall.h。
 */
#ifndef SAKE_GUEST_TRIALPOP_H
#define SAKE_GUEST_TRIALPOP_H

#include "out.h"
#include "user.h"
#define SHOWLOG_IME_VARIES
#define SHOWLOG_POS_FLAGS
#define SHOWLOG_MOUSE_VARIES
#include "showcall.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI EnableWindow(HWND hwnd, BOOL enable);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR item, LPCSTR text);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);

#define WS_TRIAL 0x82CB0000u
#define HWND_NOTOPMOST ((HWND)-2)
#define SW_HIDE 0
#define SW_SHOW 5
#define BLACK_BRUSH 4

/* 項目 40002 のあるサブメニュー。 */
static HMENU text_menu;
/* 画面の大きさを替えたか (替える前のカーソルの位置は、動かした人による)。 */
static int switched;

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
    call("place");
    done("place", (DWORD)SetWindowPos(window, HWND_NOTOPMOST, 104, 54, 816, 659, 0));
    edit = CreateWindowExA(0, "edit", NULL, 0x40010000u, 0x11A, 0x108, 0xEC, 0x14, window, (HMENU)0x64, module, NULL);
    ShowWindow(edit, SW_HIDE);
    EnableWindow(edit, FALSE);
}

#endif
