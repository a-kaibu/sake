/*
 * 資源のアイコンのクラスの、アイコンの書き換えと小さいアイコンの作られ方 (user32 の SetClassLongA・GetClassLongA)。
 *
 * 場合ごとに新しいクラスを登録し、題名の欄の無いウィンドウを通してアイコンを読み書きしてから、題名の欄のあるウィンドウを
 * 二つ作る。Child と ChildShared は初めのウィンドウが子で、Shared と ChildShared は
 * 資源でなく Windows のアイコン。書くのは、読み書きの前の値 (渡したアイコンの名前) と最後のエラーと、ウィンドウごとの
 * WM_NCCREATE に入ったときの最後のエラー (小さいアイコンを作った呼び出しだけが変わる)。作られたアイコンのハンドルは made と書く。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT DWORD WINAPI SetClassLongA(HWND hwnd, int index, LONG value);

#define WS_POPUP 0x80000000u
#define WS_CHILD 0x40000000u
#define WS_CAPTIONED 0x02CA0000u
#define MARK 1234u
#define BIG (-14)
#define SMALL (-34)

static HANDLE first;
static HANDLE second;
static DWORD entered;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_NCCREATE) {
        entered = GetLastError();
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static HWND window(const char *name, DWORD style) {
    HWND hwnd;
    SetLastError(MARK);
    hwnd = CreateWindowExA(0, name, "icon", style, 0, 0, 200, 100, NULL, NULL, GetModuleHandleA(NULL), NULL);
    put(" entered=");
    put_hex(entered);
    return hwnd;
}

static void declare(const char *name, HANDLE icon) {
    WNDCLASSA wc;
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = icon;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    RegisterClassA(&wc);
    put(name);
}

static void finish(const char *name, HWND hwnd);

static HWND begin(const char *name, HANDLE icon) {
    HWND hwnd;
    declare(name, icon);
    hwnd = window(name, WS_POPUP);
    SetLastError(MARK);
    return hwnd;
}

static void change(HWND hwnd, int index, HANDLE value) {
    HANDLE old = (HANDLE)SetClassLongA(hwnd, index, (LONG)value);
    DWORD error = GetLastError();
    put(index == BIG ? " big=" : " small=");
    put(old == NULL ? "null" : old == first ? "first" : old == second ? "second" : "made");
    put(" error=");
    put_hex(error);
    SetLastError(MARK);
}

/* 初めのウィンドウが `parent` の子。 */
static void below(const char *name, HANDLE icon, HWND parent) {
    HWND hwnd;
    declare(name, icon);
    SetLastError(MARK);
    hwnd = CreateWindowExA(0, name, "icon", WS_CHILD, 0, 0, 20, 10, parent, NULL, GetModuleHandleA(NULL), NULL);
    put(" entered=");
    put_hex(entered);
    finish(name, hwnd);
}

static void finish(const char *name, HWND hwnd) {
    HWND one = window(name, WS_CAPTIONED);
    HWND two = window(name, WS_CAPTIONED);
    put("\r\n");
    DestroyWindow(two);
    DestroyWindow(one);
    DestroyWindow(hwnd);
}

void entry(void) {
    HWND hwnd;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    first = LoadIconA(GetModuleHandleA(NULL), "MAINICON");
    second = LoadIconA(GetModuleHandleA(NULL), (LPCSTR)7);
    put("classicon: start\r\n");
    hwnd = begin("Plain", NULL);
    finish("Plain", hwnd);
    hwnd = begin("Untouched", first);
    finish("Untouched", hwnd);
    hwnd = begin("Same", first);
    change(hwnd, BIG, first);
    finish("Same", hwnd);
    hwnd = begin("Other", first);
    change(hwnd, BIG, second);
    finish("Other", hwnd);
    hwnd = begin("Cleared", first);
    change(hwnd, BIG, NULL);
    finish("Cleared", hwnd);
    hwnd = begin("Restored", first);
    change(hwnd, BIG, NULL);
    change(hwnd, BIG, first);
    finish("Restored", hwnd);
    hwnd = begin("Added", NULL);
    change(hwnd, BIG, first);
    finish("Added", hwnd);
    hwnd = begin("SmallCleared", first);
    change(hwnd, SMALL, NULL);
    finish("SmallCleared", hwnd);
    hwnd = begin("SmallGiven", first);
    change(hwnd, SMALL, second);
    finish("SmallGiven", hwnd);
    hwnd = begin("SmallTaken", first);
    change(hwnd, SMALL, second);
    change(hwnd, SMALL, NULL);
    finish("SmallTaken", hwnd);
    hwnd = begin("SmallKept", first);
    change(hwnd, SMALL, second);
    change(hwnd, BIG, second);
    finish("SmallKept", hwnd);
    hwnd = begin("SmallAlone", NULL);
    change(hwnd, SMALL, second);
    change(hwnd, SMALL, NULL);
    change(hwnd, BIG, first);
    finish("SmallAlone", hwnd);
    hwnd = begin("Later", first);
    window("Later", WS_CAPTIONED);
    SetLastError(MARK);
    change(hwnd, BIG, second);
    change(hwnd, SMALL, NULL);
    change(hwnd, BIG, NULL);
    change(hwnd, BIG, first);
    finish("Later", hwnd);
    hwnd = begin("Shared", LoadIconA(NULL, (LPCSTR)32515));
    finish("Shared", hwnd);
    hwnd = begin("Parent", NULL);
    put("\r\n");
    below("Child", first, hwnd);
    below("ChildShared", LoadIconA(NULL, (LPCSTR)32515), hwnd);
    DestroyWindow(hwnd);
    put("classicon: end\r\n");
    ExitProcess(42);
}
