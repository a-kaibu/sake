/*
 * WNDCLASSEXA のクラスの登録 (user32 の RegisterClassExA)。古いゲームは cbSize 48 の WNDCLASSEXA に、LoadIcon の
 * アイコンを hIcon と hIconSm の両方へ入れて登録する。
 *
 * - reg.*: cbSize 48 の登録 (hIconSm あり・なし)、同じ名前の二度目、cbSize 44・0・52 の答えと最後のエラー。
 * - info.*: 登録したクラスの GetClassInfoA の欄 (手続きが同じか・様式・追加のバイト・アイコン・カーソル・ブラシ)。
 * - window.*: そのクラスのウィンドウを作れるか。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct {
    UINT size;
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    LPCSTR menu_name;
    LPCSTR class_name;
    HANDLE icon_small;
} WNDCLASSEXA;

IMPORT ATOM WINAPI RegisterClassExA(const WNDCLASSEXA *wc);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);
IMPORT HANDLE WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT HANDLE WINAPI GetStockObject(int index);

#define MARK 1234u

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void result(const char *name, DWORD value) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

static ATOM try_register(const char *label, UINT size, LPCSTR name, HANDLE small, HINSTANCE instance) {
    WNDCLASSEXA wc;
    ATOM atom;
    wc.size = size;
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 4;
    wc.instance = instance;
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(4);
    wc.menu_name = NULL;
    wc.class_name = name;
    wc.icon_small = small;
    SetLastError(MARK);
    atom = RegisterClassExA(&wc);
    result(label, atom >= 0xC000u ? 1u : (DWORD)atom);
    return atom;
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA info;
    HWND hwnd;
    BOOL got;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("classexa: start\r\n");
    try_register("reg.48", 48, "SakeClassExA", LoadIconA(NULL, (LPCSTR)32512), instance);
    try_register("reg.48_no_small", 48, "SakeClassExANoSmall", NULL, instance);
    try_register("reg.again", 48, "SakeClassExA", NULL, instance);
    try_register("reg.44", 44, "SakeClassExA44", NULL, instance);
    try_register("reg.0", 0, "SakeClassExA0", NULL, instance);
    try_register("reg.52", 52, "SakeClassExA52", NULL, instance);
    SetLastError(MARK);
    got = GetClassInfoA(instance, "SakeClassExA", &info);
    result("info.got", (DWORD)(got != 0));
    put_value("info.proc_same", (DWORD)info.proc == (DWORD)proc);
    put_value("info.style", info.style);
    put_value("info.class_extra", (DWORD)info.class_extra);
    put_value("info.window_extra", (DWORD)info.window_extra);
    put_value("info.icon_same", (DWORD)info.icon == (DWORD)LoadIconA(NULL, (LPCSTR)32512));
    put_value("info.cursor_same", (DWORD)info.cursor == (DWORD)LoadCursorA(NULL, (LPCSTR)32512));
    put_value("info.background_same", (DWORD)info.background == (DWORD)GetStockObject(4));
    SetLastError(MARK);
    hwnd = CreateWindowExA(0, "SakeClassExA", "x", 0x80000000u, 0, 0, 100, 100, NULL, NULL, instance, NULL);
    result("window.made", hwnd != NULL);
    DestroyWindow(hwnd);
    put("classexa: exit\r\n");
    ExitProcess(42);
}
