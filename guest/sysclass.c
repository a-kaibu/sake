/*
 * システムのクラスの登録の中身 (user32 の GetClassInfoA) と、それを引き継いで登録したクラスの子ウィンドウの作成の縦断シナリオ。体験版
 * b502b06fe9f1 (QLIE、Delphi の CreateSubClass) は、InitCommonControlsEx の後に GetClassInfoA(自分のモジュール) と GetClassInfoA(NULL) で
 * "SysTabControl32" を問い、手続きを替えたクラスを自分のモジュールに登録して子ウィンドウを作る。
 *
 * - registered.*: InitCommonControlsEx の後の、クラスごとの GetClassInfoA の答え、最後のエラー、様式、余分のバイト、手続き・アイコン・
 *   カーソル (LoadCursorA(NULL, ...) のどれと同じか)・背景・メニュー・名前の欄。module は自分のモジュールで問う場合。
 * - create.*: 引き継いだクラスの隠れた子を隠れた親の中に作り、消す間に子の手続きへ届くメッセージの番号と wParam、答え。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);

#define MARK 1234u

static WNDPROC inherited;
static int logging;

static const char *const NAMES[] = {"SysTabControl32", "systabcontrol32", "msctls_trackbar32", "msctls_updown32", "Button",
                                    "ComboBox", "Edit", "ListBox", "ScrollBar", "Static", "SakeNoClass"};

static void value(const char *name, DWORD number) {
    put(name);
    put("=");
    put_hex(number);
}

static DWORD cursor_id(HCURSOR cursor) {
    static const DWORD ids[] = {32512, 32513, 32649};
    unsigned i;
    if (cursor == NULL) {
        return 0;
    }
    for (i = 0; i < 3; i++) {
        if (LoadCursorA(NULL, (LPCSTR)ids[i]) == cursor) {
            return ids[i];
        }
    }
    return 1;
}

static void info(HINSTANCE instance, const char *name) {
    WNDCLASSA wc;
    unsigned i;
    for (i = 0; i < sizeof wc; i++) {
        ((unsigned char *)&wc)[i] = 0xEE;
    }
    put(instance == NULL ? "  null " : "  module ");
    put(name);
    SetLastError(MARK);
    value(" found", (DWORD)GetClassInfoA(instance, name, &wc) != 0);
    value(" error", GetLastError());
    put("\r\n   ");
    if (((DWORD *)&wc)[0] == 0xEEEEEEEEu) {
        put(" untouched\r\n");
        return;
    }
    value(" style", wc.style);
    value(" class_extra", (DWORD)wc.class_extra);
    value(" window_extra", (DWORD)wc.window_extra);
    value(" proc", wc.proc != NULL);
    value(" instance", (DWORD)(wc.instance == NULL ? 0 : wc.instance == instance ? 1 : 2));
    value(" icon", wc.icon != NULL);
    value(" cursor", cursor_id(wc.cursor));
    value(" background", (DWORD)wc.background);
    value(" menu", wc.menu_name != NULL);
    value(" name", wc.class_name == name);
    put("\r\n");
}

static void infos(const char *when, HINSTANCE module) {
    unsigned i;
    put(when);
    put("\r\n");
    for (i = 0; i < sizeof NAMES / sizeof *NAMES; i++) {
        info(module, NAMES[i]);
        info(NULL, NAMES[i]);
    }
}

static LRESULT CALLBACK logged(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT answer;
    if (!logging) {
        return CallWindowProcA(inherited, hwnd, msg, wparam, lparam);
    }
    value("   > msg", msg);
    value(" wparam", wparam);
    put("\r\n");
    answer = CallWindowProcA(inherited, hwnd, msg, wparam, lparam);
    value("   < msg", msg);
    value(" answer", (DWORD)answer);
    put("\r\n");
    return answer;
}

static void create(const char *base, const char *own, DWORD style, HINSTANCE module, HWND parent) {
    WNDCLASSA wc;
    HWND child;
    put("create ");
    put(base);
    put("\r\n");
    line("  info", GetClassInfoA(NULL, base, &wc) != 0);
    inherited = wc.proc;
    wc.proc = logged;
    wc.instance = module;
    wc.class_name = own;
    wc.style = (wc.style & ~0x40E3u) | 8u;
    SetLastError(MARK);
    line("  registered", RegisterClassA(&wc) != 0);
    line("  error", GetLastError());
    logging = 1;
    SetLastError(MARK);
    child = CreateWindowExA(0, own, NULL, style, 8, 8, 200, 100, parent, NULL, module, NULL);
    line("  child", child != NULL);
    line("  error", GetLastError());
    line("  style", (DWORD)GetWindowLongA(child, -16));
    line("  ex_style", (DWORD)GetWindowLongA(child, -20));
    line("  user_data", (DWORD)GetWindowLongA(child, -21));
    SendMessageA(child, 0x130B, 0, 0);
    line("  destroyed", (DWORD)DestroyWindow(child));
    logging = 0;
}

void entry(void) {
    WNDCLASSA wc;
    HWND parent;
    HINSTANCE module = GetModuleHandleA(NULL);
    DWORD init[2] = {8, 0x3FFF};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysclass: start\r\n");
    line("init", (DWORD)InitCommonControlsEx(init));
    infos("registered", module);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeSysClassParent";
    line("class", RegisterClassA(&wc) != 0);
    parent = CreateWindowExA(0, wc.class_name, "parent", 0x06C80000u, 100, 100, 400, 300, NULL, NULL, module, NULL);
    line("parent", parent != NULL);
    create("SysTabControl32", "TPageControl", 0x46010000u, module, parent);
    line("parent.destroyed", (DWORD)DestroyWindow(parent));
    put("sysclass: exit\r\n");
    ExitProcess(42);
}
