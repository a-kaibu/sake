/*
 * 持ち主つきの題名の欄のある重なるウィンドウ (Delphi のフォーム) を作って見せる縦断シナリオ (user32 の CreateWindowExA・GetSystemMenu・
 * EnableMenuItem・SetWindowLongA・ShowWindow・DestroyWindow)。古い体験版 (b502) は、Delphi の TApplication の隠れた大きさ 0 のポップアップ
 * (様式 0x84CA0000) を持ち主にして、様式 0x06CA0000 (WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPSIBLINGS | WS_CLIPCHILDREN)・拡張の様式
 * WS_EX_CONTROLPARENT のフォームを位置 (0x17D, 0xEB)・大きさ 0x140x0xF0 で隠れたまま作り、システムメニューの最大化を灰色にし、同じ拡張の様式を
 * SetWindowLongA で書き、ShowWindow(SW_SHOWNORMAL) で見せる。
 *
 * 作る間・見せる間・その後に取り出す・壊す間に両方の手続きに届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。
 */
#include "winlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT enable);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT BOOL WINAPI SetCursorPos(int x, int y);

#define WS_APPLICATION 0x84CA0000u
#define WS_FORM 0x06CA0000u
#define WS_EX_FORM 0x00010000u
#define SC_MAXIMIZE 0xF030u
#define MF_GRAYED 1u
#define SW_SHOWNORMAL 1

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND owner;
    HWND form;
    HMENU menu;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ownedform: start\r\n");
    /* フォームの外に置いて、画面の大きさで変わるマウスのメッセージを来させない。 */
    SetCursorPos(10, 10);
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = naming_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "TApplication";
    put_value("class.owner", RegisterClassA(&wc) != 0);
    put("\r\n");
    wc.class_name = "TForm1";
    put_value("class.form", RegisterClassA(&wc) != 0);
    put("\r\n");
    owner = CreateWindowExA(0, "TApplication", "Application", WS_APPLICATION, 0, 0, 0, 0, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    logging = 1;
    call_begin("create");
    name_next(1, "form");
    form = CreateWindowExA(WS_EX_FORM, "TForm1", "Form1", WS_FORM, 0x17D, 0xEB, 0x140, 0xF0, owner, NULL, module, NULL);
    call_end("create", form != NULL);
    put_family("form", form);
    put_family("owner", owner);
    call_begin("system");
    menu = GetSystemMenu(form, FALSE);
    call_end("system", menu != NULL);
    call_begin("enable");
    call_end("enable", (DWORD)EnableMenuItem(menu, SC_MAXIMIZE, MF_GRAYED));
    call_begin("exstyle");
    call_end("exstyle", (DWORD)SetWindowLongA(form, GWL_EXSTYLE, 0x10100));
    call_begin("show");
    call_end("show", (DWORD)ShowWindow(form, SW_SHOWNORMAL));
    put_family("form", form);
    /* 見せた後の最初の PeekMessageA が残す最後のエラーは、実行ごとに変わる。 */
    watched_by_others = 1;
    drain();
    watched_by_others = 0;
    call_begin("destroy.form");
    call_end("destroy.form", (DWORD)DestroyWindow(form));
    drain();
    put_family("owner", owner);
    call_begin("destroy.owner");
    call_end("destroy.owner", (DWORD)DestroyWindow(owner));
    drain();
    put("ownedform: end\r\n");
    ExitProcess(42);
}
