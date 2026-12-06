/*
 * メニューの項目の印の縦断シナリオ (user32 の SetMenuItemInfoA の MIIM_STATE と GetMenuState)。NScripter はウィンドウの
 * WM_CREATE とメニューの命令で SetMenuItemInfoA(メニュー, 番号, FALSE, {cbSize 0x2C, MIIM_STATE, fState 0 か
 * MFS_CHECKED}) を呼び、項目の印をつけ外しする (番号はポップアップの中の項目)。
 *
 * 資源は guest/menustate.rc (体験版の IDR_MENU と同じ形の表と、同じ番号 7 の項目がポップアップの中と最上段にある SAKEDUP)。
 * - 番号と位置で読む GetMenuState: 印のある項目・無い項目・入れ子の項目・ポップアップ・無い番号・範囲の外の位置・
 *   無いハンドル。
 * - SetMenuItemInfoA で印をつける・外す (最上段・ポップアップの中・入れ子の中・二度目)。無い番号、無いハンドル、
 *   cbSize の 48 と他の大きさ。
 * - 同じ番号が二つあるとき、どちらの印が変わるか。
 * - メニューつきのウィンドウのメニューの印を変える間に、手続きへ来るメッセージの数。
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
    char *text;
    UINT text_length;
    void *bitmap;
} MENUITEMINFOA;

IMPORT HMENU WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI SetMenuItemInfoA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFOA *info);

#define WS_NSCRIPTER 0x02CA0000u
#define MARK 1234u
#define MF_BYCOMMAND 0x0000u
#define MF_BYPOSITION 0x0400u
#define MIIM_STATE 0x0001u
#define MFS_CHECKED 0x0008u

static DWORD messages;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void error_line(void) {
    put_value(" error", GetLastError());
    put("\r\n");
}

static void state(const char *name, HMENU menu, UINT item, UINT flags) {
    SetLastError(MARK);
    put_value(name, GetMenuState(menu, item, flags));
    error_line();
}

static void set_sized(const char *name, HMENU menu, UINT id, UINT size, UINT value) {
    MENUITEMINFOA info;
    unsigned char *bytes = (unsigned char *)&info;
    UINT i;
    for (i = 0; i < sizeof info; i++) {
        bytes[i] = 0;
    }
    info.size = size;
    info.mask = MIIM_STATE;
    info.state = value;
    SetLastError(MARK);
    put_value(name, (DWORD)SetMenuItemInfoA(menu, id, FALSE, &info));
    error_line();
}

static void set(const char *name, HMENU menu, UINT id, UINT value) {
    set_sized(name, menu, id, 0x2Cu, value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    messages++;
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    HINSTANCE module;
    HMENU menu;
    HMENU dup;
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menustate: start\r\n");
    module = GetModuleHandleA(NULL);
    menu = LoadMenuA(module, "IDR_MENU");

    state("state.checked", menu, 40003, MF_BYCOMMAND);
    state("state.plain", menu, 40004, MF_BYCOMMAND);
    state("state.nested", menu, 40021, MF_BYCOMMAND);
    state("state.top", menu, 40006, MF_BYCOMMAND);
    state("state.missing", menu, 12345, MF_BYCOMMAND);
    state("state.position.command", menu, 5, MF_BYPOSITION);
    state("state.position.popup", menu, 0, MF_BYPOSITION);
    state("state.position.nested_popup", GetSubMenu(menu, 7), 1, MF_BYPOSITION);
    state("state.position.out", menu, 10, MF_BYPOSITION);
    state("state.bad", (HMENU)0x1234, 40003, MF_BYCOMMAND);

    set("set.check", menu, 40004, MFS_CHECKED);
    state("set.check.state", menu, 40004, MF_BYCOMMAND);
    set("set.again", menu, 40004, MFS_CHECKED);
    state("set.again.state", menu, 40004, MF_BYCOMMAND);
    set("set.clear", menu, 40003, 0);
    state("set.clear.state", menu, 40003, MF_BYCOMMAND);
    set("set.clear_plain", menu, 40002, 0);
    state("set.clear_plain.state", menu, 40002, MF_BYCOMMAND);
    set("set.nested", menu, 40021, 0);
    state("set.nested.state", menu, 40021, MF_BYCOMMAND);
    set("set.nested_check", menu, 40022, MFS_CHECKED);
    state("set.nested_check.state", menu, 40022, MF_BYCOMMAND);
    set("set.top", menu, 40006, MFS_CHECKED);
    state("set.top.state", menu, 40006, MF_BYCOMMAND);
    state("set.top.position", menu, 5, MF_BYPOSITION);
    set("set.missing", menu, 12345, MFS_CHECKED);
    set("set.bad", (HMENU)0x1234, 40004, MFS_CHECKED);
    set_sized("size.48", menu, 40014, 48, MFS_CHECKED);
    state("size.48.state", menu, 40014, MF_BYCOMMAND);
    set_sized("size.0", menu, 40016, 0, MFS_CHECKED);
    state("size.0.state", menu, 40016, MF_BYCOMMAND);
    set_sized("size.43", menu, 40016, 43, MFS_CHECKED);
    state("size.43.state", menu, 40016, MF_BYCOMMAND);
    set_sized("size.49", menu, 40016, 49, MFS_CHECKED);
    state("size.49.state", menu, 40016, MF_BYCOMMAND);
    set_sized("size.100", menu, 40016, 100, MFS_CHECKED);
    state("size.100.state", menu, 40016, MF_BYCOMMAND);

    dup = LoadMenuA(module, "SAKEDUP");
    set("dup.check", dup, 7, MFS_CHECKED);
    state("dup.top", dup, 1, MF_BYPOSITION);
    state("dup.sub", GetSubMenu(dup, 0), 0, MF_BYPOSITION);
    state("dup.command", dup, 7, MF_BYCOMMAND);

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeMenuState";
    put_value("class", RegisterClassA(&wc) != 0);
    put("\r\n");
    menu = LoadMenuA(module, "IDR_MENU");
    window = CreateWindowExA(0, "SakeMenuState", "menu", WS_NSCRIPTER, 0, 0, 656, 300, NULL, menu, module, NULL);
    put_value("window", window != NULL);
    put("\r\n");
    messages = 0;
    set("window.nested", menu, 40004, MFS_CHECKED);
    put_value("window.nested.messages", messages);
    put("\r\n");
    messages = 0;
    set("window.top", menu, 40006, MFS_CHECKED);
    put_value("window.top.messages", messages);
    put("\r\n");
    state("window.top.state", menu, 40006, MF_BYCOMMAND);
    DestroyWindow(window);
    put("menustate: end\r\n");
    ExitProcess(42);
}
