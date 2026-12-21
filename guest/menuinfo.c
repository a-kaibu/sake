/*
 * メニューの項目を書き換える SetMenuItemInfoA の縦断シナリオ: MIIM_SUBMENU・MIIM_TYPE・MIIM_TYPE | MIIM_STATE。
 * 体験版 a3fd は、CreatePopupMenu と AppendMenuA で作ったポップアップを資源のメニューの番号の項目へ MIIM_SUBMENU で
 * つなぎ、その項目の名前を MIIM_TYPE で、名前と灰色の状態を MIIM_TYPE | MIIM_STATE (fState は 0 か 3) で書き換える。
 *
 * 資源は guest/menuinfo.rc。変えた項目を、番号と位置の GetMenuState・GetMenuItemID・GetSubMenu・GetMenuStringA で読む。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT size;
    UINT mask;
    UINT type;
    UINT state;
    UINT id;
    HMENU sub;
    void *checked;
    void *unchecked;
    DWORD data;
    const char *text;
    UINT text_length;
} MENUITEMINFOA;

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT id, LPCSTR text);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);
IMPORT BOOL WINAPI SetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);

#define WS_FRAMED 0x02CA0000u
#define MARK 1234u
#define BYPOSITION 0x0400u
#define MIIM_STATE 0x1u
#define MIIM_SUBMENU 0x4u
#define MIIM_TYPE 0x10u

static DWORD messages;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    messages++;
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

/* 項目の番号と位置での見え方。 */
static void show(const char *name, HMENU menu, UINT item, UINT flags) {
    char text[32];
    int length;
    text[0] = 0;
    put(name);
    SetLastError(MARK);
    field(" state=", GetMenuState(menu, item, flags));
    length = GetMenuStringA(menu, item, text, sizeof text, flags);
    field(" length=", (DWORD)length);
    put(" text=");
    put(text);
    field(" error=", GetLastError());
    put("\r\n");
}

static void place(const char *name, HMENU menu, int position, HMENU expected) {
    HMENU sub;
    put(name);
    SetLastError(MARK);
    field(" id=", GetMenuItemID(menu, position));
    sub = GetSubMenu(menu, position);
    field(" sub=", sub != NULL);
    field(" expected=", sub == expected);
    field(" error=", GetLastError());
    put("\r\n");
}

static void set(const char *name, HMENU menu, UINT item, UINT mask, UINT state, HMENU sub, const char *text) {
    MENUITEMINFOA info;
    unsigned char *bytes = (unsigned char *)&info;
    BOOL result;
    DWORD i;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0;
    }
    info.size = sizeof info;
    info.mask = mask;
    info.state = state;
    info.sub = sub;
    info.text = text;
    messages = 0;
    SetLastError(MARK);
    result = SetMenuItemInfoA(menu, item, FALSE, &info);
    put(name);
    field("=", (DWORD)result);
    field(" error=", GetLastError());
    field(" messages=", messages);
    put("\r\n");
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    HMENU menu;
    HMENU file;
    HMENU first;
    HMENU second;
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    menu = LoadMenuA(instance, "SAKEINFO");
    file = GetSubMenu(menu, 0);
    first = CreatePopupMenu();
    second = CreatePopupMenu();
    AppendMenuA(first, 0, 48001, "one");
    AppendMenuA(first, 0, 48002, "two");
    AppendMenuA(first, 0, 48003, "three");
    AppendMenuA(second, 0, 49001, "alpha");

    /* 名前と状態。 */
    set("text", first, 48001, MIIM_TYPE, 0, NULL, "uno");
    show("text.item", first, 48001, 0);
    set("text_gray", first, 48002, MIIM_TYPE | MIIM_STATE, 3, NULL, "dos");
    show("text_gray.item", first, 48002, 0);
    set("gray_text", first, 48002, MIIM_TYPE, 0, NULL, "deux");
    show("gray_text.item", first, 48002, 0);
    set("text_enable", first, 48002, MIIM_TYPE | MIIM_STATE, 0, NULL, "zwei");
    show("text_enable.item", first, 48002, 0);
    set("state_gray", first, 48003, MIIM_STATE, 3, NULL, NULL);
    show("state_gray.item", first, 48003, 0);
    set("state_gray_check", first, 48003, MIIM_STATE, 0xB, NULL, NULL);
    show("state_gray_check.item", first, 48003, 0);
    set("state_enable", first, 48003, MIIM_STATE, 0, NULL, NULL);
    show("state_enable.item", first, 48003, 0);
    set("text.empty", first, 48003, MIIM_TYPE, 0, NULL, "");
    show("text.empty.item", first, 48003, 0);
    set("text.missing", first, 12345, MIIM_TYPE, 0, NULL, "none");

    /* 番号の項目へサブメニューをつなぐ。 */
    place("sub.before", file, 1, NULL);
    set("sub", menu, 40110, MIIM_SUBMENU, 0, first, NULL);
    place("sub.after", file, 1, first);
    show("sub.by_id", menu, 40110, 0);
    show("sub.by_position", file, 1, BYPOSITION);
    show("sub.inner", menu, 48002, 0);
    line("sub.count", (DWORD)GetMenuItemCount(file));
    set("sub.checked", menu, 40111, MIIM_SUBMENU, 0, second, NULL);
    place("sub.checked.after", file, 2, second);
    show("sub.checked.by_id", menu, 40111, 0);
    show("sub.checked.by_position", file, 2, BYPOSITION);
    set("sub.missing", menu, 40186, MIIM_SUBMENU, 0, second, NULL);
    set("sub.text", menu, 40110, MIIM_TYPE, 0, NULL, "joined");
    show("sub.text.by_position", file, 1, BYPOSITION);
    set("sub.inner_text", menu, 48001, MIIM_TYPE | MIIM_STATE, 3, NULL, "deep");
    show("sub.inner_text.item", first, 48001, 0);
    set("sub.gray", menu, 40110, MIIM_STATE, 3, NULL, NULL);
    show("sub.gray.by_position", file, 1, BYPOSITION);
    set("sub.enable", menu, 40110, MIIM_STATE, 0, NULL, NULL);
    show("sub.enable.by_position", file, 1, BYPOSITION);

    /* ウィンドウのメニューの、ポップアップの中の項目。 */
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeMenuInfo";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeMenuInfo", "menuinfo", WS_FRAMED, 10, 10, 300, 200, NULL, menu, instance, NULL);
    line("window", window != NULL);
    set("window.text", menu, 48001, MIIM_TYPE | MIIM_STATE, 0, NULL, "window");
    show("window.text.item", menu, 48001, 0);
    set("window.unlink", menu, 40111, MIIM_SUBMENU, 0, NULL, NULL);
    place("window.unlink.after", file, 2, NULL);
    show("window.unlink.item", menu, 40111, 0);
    line("unlinked.count", (DWORD)GetMenuItemCount(second));
    set("window.link", menu, 40112, MIIM_SUBMENU, 0, second, NULL);
    line("linked.count", (DWORD)GetMenuItemCount(second));
    DestroyWindow(window);
    line("destroyed.first", (DWORD)GetMenuItemCount(first));
    line("destroyed.second", (DWORD)GetMenuItemCount(second));
    put("menuinfo: exit\r\n");
    ExitProcess(42);
}
