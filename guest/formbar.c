/*
 * 隠れたフォームのメニューの行の縦断シナリオ (user32 の SetMenu・DrawMenuBar・InsertMenuItemA・RemoveMenu・DestroyMenu・SetWindowPos)。体験版 9ecf の VCL の
 * TMainMenu は、付けたままのメニューの項目を足し引きし、付けたままのメニューを DestroyMenu で壊してから作り直したメニューを SetMenu で付ける。
 *
 * 行に項目を足す・外す・全て外す・壊すごとに、項目の数と GetMenu の答え、ウィンドウとクライアントの長方形、手続きに届くメッセージを書く。
 */
#include "winlog.h"
typedef struct {
 UINT size;
 UINT mask;
 UINT type;
 UINT state;
 UINT id;
 HMENU submenu;
 HANDLE checked;
 HANDLE unchecked;
 DWORD data;
 char *text;
 UINT length;
} MENUITEMINFO;
IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI DestroyMenu(HMENU menu);
IMPORT BOOL WINAPI SetMenu(HWND hwnd, HMENU menu);
IMPORT HMENU WINAPI GetMenu(HWND hwnd);
IMPORT BOOL WINAPI DrawMenuBar(HWND hwnd);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT BOOL WINAPI InsertMenuItemA(HMENU menu, UINT item, BOOL by_position, const MENUITEMINFO *info);
IMPORT BOOL WINAPI RemoveMenu(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT int WINAPI GetSystemMetrics(int index);
static HWND form;
static HMENU popups[8];
static void add(HMENU menu, UINT at, const char *text, UINT id, HMENU submenu) {
 MENUITEMINFO info = {sizeof info, 0x3F, 0, 0, 0, NULL, NULL, NULL, 0, NULL, 0};
 info.id = id;
 info.submenu = submenu;
 info.text = (char *)text;
 call_begin("insert");
 call_end(text, (DWORD)InsertMenuItemA(menu, at, TRUE, &info));
}
static HMENU bar_menu(int count) {
 static const char *names[] = {"&System", "&Display", "&Character", "&Forward", "&Debug", "&Window size", "&Help and more"};
 HMENU bar = CreateMenu();
 int i;
 for (i = 0; i < count; i++) {
  popups[i] = CreatePopupMenu();
  add(popups[i], 0, "&Quit", 0x71u + (UINT)i, NULL);
  add(bar, 0xFFFFFFFFu, names[i], 0x51u + (UINT)i, popups[i]);
 }
 return bar;
}
static void put_bar(HMENU menu) {
 RECT rect;
 put_value("  count", (DWORD)GetMenuItemCount(menu));
 put_value(" same", GetMenu(form) == menu);
 put_value(" first_popup", (DWORD)GetMenuItemCount(popups[0]));
 GetWindowRect(form, &rect);
 put_screen_rect(" window", &rect);
 GetClientRect(form, &rect);
 put_rect(" client", &rect);
 put("\r\n");
}
static void set_menu(const char *name, HMENU menu) {
    call_begin(name);
 call_end(name, (DWORD)SetMenu(form, menu));
 put_bar(menu);
}
static void draw(const char *name, HMENU menu) {
    call_begin(name);
 call_end(name, (DWORD)DrawMenuBar(form));
 put_bar(menu);
}
static void take(const char *name, HMENU menu, UINT at) {
    call_begin(name);
 call_end(name, (DWORD)RemoveMenu(menu, at, 0x400));
 put_bar(menu);
}
static void place(const char *name, int cx, int cy) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(form, NULL, 26, 26, cx, cy, 0x14));
}
static void destroy(const char *name, HMENU menu) {
    call_begin(name);
 call_end(name, (DWORD)DestroyMenu(menu));
 put_value("  same", GetMenu(form) == menu);
 put_value(" first_popup", (DWORD)GetMenuItemCount(popups[0]));
 put("\r\n");
}
void entry(void) {
 HINSTANCE module;
 WNDCLASSA wc = {0, naming_proc, 0, 0, NULL, NULL, NULL, NULL, NULL, "SakeFormBar"};
 HMENU menu;
 int i;
 out = GetStdHandle(STD_OUTPUT_HANDLE);
 put("formbar: start\r\n");
 GetSystemMetrics(0);
 module = GetModuleHandleA(NULL);
 wc.instance = module;
 put_value("class", RegisterClassA(&wc) != 0);
 put("\r\n");
 logging = 1;
 call_begin("create");
 name_next(0, "form");
 form = CreateWindowExA(0x10000u, "SakeFormBar", "Form", 0x06CF0000u, 26, 26, 0x143, 0xE3, NULL, NULL, module, NULL);
 call_end("create", form != NULL);
 menu = bar_menu(1);
 set_menu("set.one", menu);
 draw("draw.one", menu);
 take("take.last", menu, 0);
 destroy("destroy.empty", menu);
 menu = bar_menu(7);
 set_menu("set.seven", menu);
 draw("draw.seven", menu);
 take("take.middle", menu, 3);
 take("take.over", menu, 9);
 take("take.first", menu, 0);
    place("size.taken", 0x143, 0xE4);
 draw("draw.five", menu);
 add(menu, 1, "Inserted", 0x61, NULL);
 put_bar(menu);
 draw("draw.inserted", menu);
 for (i = 0; i < 6; i++) {
  take("take.all", menu, 0);
 }
    place("size.empty", 0x153, 0xE4);
 draw("draw.empty", menu);
 set_menu("set.empty", menu);
 add(menu, 0, "Again", 0x62, NULL);
    place("size.again", 0x143, 0xE4);
 draw("draw.again", menu);
 take("take.again", menu, 0);
 destroy("destroy.again", menu);
    place("size.destroyed", 0x153, 0xE4);
 menu = bar_menu(3);
 set_menu("set.three", menu);
 take("take.fresh", menu, 0);
 destroy("destroy.partly", menu);
 draw("draw.destroyed", menu);
 menu = bar_menu(1);
 set_menu("set.last", menu);
 call_begin("destroy.form");
 call_end("destroy.form", (DWORD)DestroyWindow(form));
 logging = 0;
 put("formbar: end\r\n");
 ExitProcess(42);
}
