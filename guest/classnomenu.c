/*
 * 資源の無いクラスのメニューの縦断シナリオ (user32 の RegisterClassA・CreateWindowExA)。体験版 0b71 は
 * WNDCLASSA の lpszMenuName に Shift_JIS の題名の文字列を書くが、実行ファイルにメニューの資源 (RT_MENU) は無い。
 * この実行ファイルも資源の表 (guest/classnomenu.rc) に文字列だけを持ち、メニューの資源は無い。
 *
 * - register.<名前>: 登録の答えが 0 でないか。
 * - <名前>.msg: 作る間に手続きが受けたメッセージの番号の順。
 * - <名前>.made・menu・error: 作れたか、GetMenu が NULL でないか、作った後の最後のエラー (作る前に 0x1234 にする)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI GetMenu(HWND hwnd);

static const char *label;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    put(label);
    put(".msg=");
    put_hex(msg);
    put("\r\n");
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void scenario(const char *name, const char *class_name, LPCSTR menu_name, HINSTANCE instance) {
    WNDCLASSA wc;
    HWND hwnd;
    DWORD error;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = menu_name;
    wc.class_name = class_name;
    label = name;
    put("register.");
    put(name);
    put("=");
    put_hex(RegisterClassA(&wc) != 0);
    put("\r\n");
    SetLastError(0x1234);
    hwnd = CreateWindowExA(0, class_name, "nomenu", 0x00CA0000u, 0, 0, 640, 480, NULL, NULL, instance, NULL);
    error = GetLastError();
    put(name);
    put(".made=");
    put_hex(hwnd != NULL);
    put(" menu=");
    put_hex(GetMenu(hwnd) != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    label = "destroy";
    DestroyWindow(hwnd);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("classnomenu: start\r\n");
    scenario("ascii", "SakeNoMenuAscii", "NoSuchMenu", instance);
    scenario("sjis", "SakeNoMenuSjis", "\x92\xc5\x96\xbc\x97\xa2\x8f\x8f v2.48", instance);
    scenario("number", "SakeNoMenuNumber", (LPCSTR)7, instance);
    put("classnomenu: exit\r\n");
    ExitProcess(42);
}
