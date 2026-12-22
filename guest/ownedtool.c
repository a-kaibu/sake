/*
 * 持ち主つきの道具のウィンドウ (Delphi のフォーム) と、その隠れた子ウィンドウの縦断シナリオ (user32 の CreateWindowExA・SetWindowLongA・
 * GetDlgCtrlID・SetWindowPos・GetWindow・InvalidateRect・ShowWindow・DestroyWindow)。吉里吉里2 の体験版 (9ecf) は、Delphi の TApplication の
 * 隠れた大きさ 0 のポップアップ (様式 0x84CA0000) を持ち主にして、様式 0x06C80000・拡張の様式 WS_EX_TOOLWINDOW のフォームを隠れたまま作り、
 * その子に様式 0x46000000・拡張の様式 WS_EX_CLIENTEDGE | WS_EX_CONTROLPARENT のウィンドウを題名 NULL で作って、番号を自分のハンドルにし、
 * 重ね順の上と下へ動かし、最後にフォームを見せる。
 *
 * 各呼び出しの間とその後に取り出す、三つの手続きに届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。子は二つ作り、
 * 重ね順は GetWindow(GW_CHILD) で確かめる。フォームは決まった位置に置く (体験版は CW_USEDEFAULT で、位置が画面で変わる)。
 */
#include "winlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);

#define WS_APPLICATION 0x84CA0000u
#define WS_FORM 0x06C80000u
#define WS_EX_FORM 0x00000080u
#define WS_PANEL 0x46000000u
#define WS_EX_PANEL 0x00010200u
#define HWND_TOP ((HWND)0)
#define HWND_BOTTOM ((HWND)1)
#define SWP_ORDER 0x13u
#define SW_SHOWNORMAL 1

static HINSTANCE module;

static HWND panel(HWND parent, int slot, const char *name) {
    HWND window;
    call_begin(name);
    name_next(slot, name);
    window = CreateWindowExA(WS_EX_PANEL, "TPanel", NULL, WS_PANEL, 0, 0, 0x13B, 0xC8, parent, NULL, module, NULL);
    call_end(name, window != NULL);
    return window;
}

static void order(const char *name, HWND window, HWND after, HWND parent) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(window, after, 0, 0, 0, 0, SWP_ORDER));
    put_window("top child", GetWindow(parent, GW_CHILD));
    put("\r\n");
}

void entry(void) {
    WNDCLASSA wc;
    HWND owner;
    HWND form;
    HWND first;
    HWND second;
    LONG old;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ownedtool: start\r\n");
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
    wc.class_name = "TToolForm";
    put_value("class.form", RegisterClassA(&wc) != 0);
    put("\r\n");
    wc.icon = NULL;
    wc.class_name = "TPanel";
    put_value("class.panel", RegisterClassA(&wc) != 0);
    put("\r\n");
    owner = CreateWindowExA(0, "TApplication", "Application", WS_APPLICATION, 0, 0, 0, 0, NULL, NULL, module, NULL);
    watch(0, owner, "owner");
    logging = 1;
    call_begin("form");
    name_next(1, "form");
    form = CreateWindowExA(WS_EX_FORM, "TToolForm", "ToolForm", WS_FORM, 60, 40, 0x140, 0xF0, owner, NULL, module, NULL);
    call_end("form", form != NULL);
    put_family("form", form);
    first = panel(form, 2, "first");
    put_family("first", first);
    second = panel(form, 3, "second");
    put_family("second", second);
    put_window("top child", GetWindow(form, GW_CHILD));
    put("\r\n");
    call_begin("id");
    old = SetWindowLongA(first, GWL_ID, (LONG)first);
    call_end("id", (DWORD)old);
    put_window("first id", (HWND)GetDlgCtrlID(first));
    put_window(" long", (HWND)GetWindowLongA(first, GWL_ID));
    put("\r\n");
    order("second.top", second, HWND_TOP, form);
    order("second.top.again", second, HWND_TOP, form);
    order("second.bottom", second, HWND_BOTTOM, form);
    order("second.bottom.again", second, HWND_BOTTOM, form);
    call_begin("invalidate");
    call_end("invalidate", (DWORD)InvalidateRect(first, NULL, TRUE));
    drain();
    call_begin("show");
    call_end("show", (DWORD)ShowWindow(form, SW_SHOWNORMAL));
    drain();
    put_family("form", form);
    call_begin("destroy.owner");
    call_end("destroy.owner", (DWORD)DestroyWindow(owner));
    put_value("alive form", (DWORD)IsWindow(form));
    put_value(" first", (DWORD)IsWindow(first));
    put_value(" second", (DWORD)IsWindow(second));
    put("\r\n");
    drain();
    put("ownedtool: end\r\n");
    ExitProcess(42);
}
