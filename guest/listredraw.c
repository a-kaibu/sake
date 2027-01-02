/*
 * 画面に出した SysListView32 の WM_SETREDRAW で描き直しを止めて戻す動きを問うゲスト。場面の作り方は `listshow.h`。
 */
#include "listshow.h"

IMPORT BOOL WINAPI GetUpdateRect(HWND hwnd, RECT *rect, BOOL erase);

#define WM_SETREDRAW_NUMBER 0x000Bu

/* 描き直しを待つ長方形。 */
static void waiting(const char *label, HWND list) {
    RECT rect = {0, 0, 0, 0};
    put(label);
    number(" update=", GetUpdateRect(list, &rect, 0));
    number(" left=", (int)rect.left);
    number(" top=", (int)rect.top);
    number(" right=", (int)rect.right);
    number(" bottom=", (int)rect.bottom);
    put("\r\n");
}

static void redraw(const char *name, HWND list, int on) {
    say(" redraw=", (DWORD)SendMessageA(list, WM_SETREDRAW_NUMBER, (WPARAM)on, 0));
    waiting(on ? "on" : "off", list);
    number(" visible=", IsWindowVisible(list));
    put("\r\n");
    dumped(name, list);
}

/* 絵を止めて何もせず、戻す。 */
static void idle(HWND parent, void *images, HGDIOBJ font) {
    int flags = FOCUSED | CARET;
    HWND list = opened("redraw idle", parent, 0x46010241u, images, font, flags);
    redraw("redraw idle", list, 0);
    redraw("redraw idle", list, 1);
    UpdateWindow(list);
    waiting("updated", list);
    closed("redraw idle", parent, list, flags);
}

/* 絵を止めている間に状態を変える。 */
static void stated(HWND parent, void *images, HGDIOBJ font) {
    int flags = FOCUSED | CARET;
    Item state = {0};
    HWND list = opened("redraw state", parent, 0x46010241u, images, font, flags);
    redraw("redraw state", list, 0);
    state.state = 3;
    state.state_mask = 3;
    SendMessageA(list, LVM_FIRST + 43u, 0, (LPARAM)&state);
    waiting("stated", list);
    UpdateWindow(list);
    waiting("updated", list);
    dumped("redraw state", list);
    redraw("redraw state", list, 1);
    UpdateWindow(list);
    waiting("updated", list);
    closed("redraw state", parent, list, flags);
}

/* 7-Zip File Manager のフォルダーを開く順: 全て消してから絵を止め、項目を足し、状態を置いて戻す。 */
static void refilled(HWND parent, void *images, HGDIOBJ font) {
    int flags = FOCUSED | CARET;
    Item state = {0};
    HWND list = opened("redraw refill", parent, 0x46010241u, images, font, flags);
    put("delete all\r\n");
    SendMessageA(list, LVM_FIRST + 9u, 0, 0);
    waiting("deleted", list);
    dumped("redraw refill", list);
    redraw("redraw refill", list, 0);
    add(list, 0, "Again", "1", 0);
    add(list, 1, "More", "22", 1);
    waiting("added", list);
    state.state = 3;
    state.state_mask = 3;
    SendMessageA(list, LVM_FIRST + 43u, 1, (LPARAM)&state);
    waiting("stated", list);
    redraw("redraw refill", list, 1);
    UpdateWindow(list);
    waiting("updated", list);
    closed("redraw refill", parent, list, flags);
}

static void run(void) {
    void *images;
    HGDIOBJ font;
    HWND parent = prepared(&images, &font);
    idle(parent, images, font);
    stated(parent, images, font);
    refilled(parent, images, font);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listredraw: start\r\n");
    run();
    put("listredraw: end\r\n");
    ExitProcess(42);
}
