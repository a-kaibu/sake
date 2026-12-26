/*
 * x64 のウィンドウの値: GetWindowLongPtr・SetWindowLongPtr と GetWindowLong・SetWindowLong の A 版と W 版。利用者の値、追加のバイト、
 * 様式、子の番号、手続きを、64 ビットの値で読み書きする。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値 (ハンドル、
 * アトム、番地) を含めない。
 */
#include "out.h"

typedef void *HWND;
typedef void *HINSTANCE;
typedef unsigned int UINT;
typedef unsigned long long WPARAM;
typedef long long LPARAM;
typedef long long LRESULT;
typedef long long LONG_PTR;
typedef unsigned short ATOM;
typedef unsigned long long QWORD;

typedef LRESULT(WINAPI *WNDPROC)(HWND, UINT, WPARAM, LPARAM);

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    void *icon;
    void *cursor;
    void *background;
    const char *menu_name;
    const char *class_name;
} WNDCLASSA;

IMPORT HINSTANCE WINAPI GetModuleHandleA(const char *name);
IMPORT void WINAPI SetLastError(DWORD code);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT ATOM WINAPI RegisterClassA(const WNDCLASSA *wc);
IMPORT BOOL WINAPI UnregisterClassA(const char *name, HINSTANCE instance);
IMPORT HWND WINAPI CreateWindowExA(DWORD ex_style, const char *class_name, const char *name, DWORD style, int x, int y, int cx,
                                   int cy, HWND parent, void *menu, HINSTANCE instance, void *param);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT LRESULT WINAPI DefWindowProcA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);
IMPORT LONG WINAPI SetWindowLongW(HWND hwnd, int index, LONG value);
IMPORT LONG_PTR WINAPI GetWindowLongPtrA(HWND hwnd, int index);
IMPORT LONG_PTR WINAPI GetWindowLongPtrW(HWND hwnd, int index);
IMPORT LONG_PTR WINAPI SetWindowLongPtrA(HWND hwnd, int index, LONG_PTR value);
IMPORT LONG_PTR WINAPI SetWindowLongPtrW(HWND hwnd, int index, LONG_PTR value);

#define WS_POPUP 0x80000000u
#define WS_CHILD 0x40000000u
#define GWL_WNDPROC (-4)
#define GWL_HINSTANCE (-6)
#define GWL_HWNDPARENT (-8)
#define GWL_ID (-12)
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define GWL_USERDATA (-21)
#define WM_APP 0x8000u

static void put_long(const char *name, QWORD value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put_hex((DWORD)value);
    put("\r\n");
}

static LRESULT WINAPI procedure(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_APP) {
        return (LRESULT)(wparam + 1);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT WINAPI replaced(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_APP) {
        return procedure(hwnd, msg, wparam, lparam) + 100;
    }
    return procedure(hwnd, msg, wparam, lparam);
}

static void user_data(HWND hwnd) {
    put_long("user.first", (QWORD)GetWindowLongPtrA(hwnd, GWL_USERDATA));
    put_long("user.set", (QWORD)SetWindowLongPtrA(hwnd, GWL_USERDATA, (LONG_PTR)0x123456789abcdef0ULL));
    put_long("user.a", (QWORD)GetWindowLongPtrA(hwnd, GWL_USERDATA));
    put_long("user.w", (QWORD)GetWindowLongPtrW(hwnd, GWL_USERDATA));
    line("user.long.a", (DWORD)GetWindowLongA(hwnd, GWL_USERDATA));
    line("user.long.w", (DWORD)GetWindowLongW(hwnd, GWL_USERDATA));
    line("user.long.set", (DWORD)SetWindowLongA(hwnd, GWL_USERDATA, (LONG)0x80000001u));
    put_long("user.after.long", (QWORD)GetWindowLongPtrA(hwnd, GWL_USERDATA));
    put_long("user.set.w", (QWORD)SetWindowLongPtrW(hwnd, GWL_USERDATA, (LONG_PTR)-2));
    line("user.long.set.w", (DWORD)SetWindowLongW(hwnd, GWL_USERDATA, 7));
    put_long("user.last", (QWORD)GetWindowLongPtrW(hwnd, GWL_USERDATA));
}

static void extra(HWND hwnd) {
    put_long("extra.set0", (QWORD)SetWindowLongPtrA(hwnd, 0, (LONG_PTR)0x1122334455667788ULL));
    put_long("extra.set8", (QWORD)SetWindowLongPtrW(hwnd, 8, (LONG_PTR)0x99aabbccddeeff00ULL));
    put_long("extra.get0", (QWORD)GetWindowLongPtrW(hwnd, 0));
    put_long("extra.get4", (QWORD)GetWindowLongPtrA(hwnd, 4));
    put_long("extra.get8", (QWORD)GetWindowLongPtrA(hwnd, 8));
    line("extra.long4", (DWORD)GetWindowLongA(hwnd, 4));
    line("extra.long.set4", (DWORD)SetWindowLongW(hwnd, 4, (LONG)0xcafef00du));
    put_long("extra.after", (QWORD)GetWindowLongPtrW(hwnd, 0));
    SetLastError(0);
    put_long("extra.past.get", (QWORD)GetWindowLongPtrA(hwnd, 9));
    line("extra.past.get.error", GetLastError());
    SetLastError(0);
    put_long("extra.past.set", (QWORD)SetWindowLongPtrW(hwnd, 12, 5));
    line("extra.past.set.error", GetLastError());
    put_long("extra.kept", (QWORD)GetWindowLongPtrW(hwnd, 8));
}

static void named(HWND hwnd, HINSTANCE instance) {
    put_long("style", (QWORD)GetWindowLongPtrA(hwnd, GWL_STYLE));
    put_long("exstyle", (QWORD)GetWindowLongPtrW(hwnd, GWL_EXSTYLE));
    line("style.long", (DWORD)GetWindowLongW(hwnd, GWL_STYLE));
    line("instance", GetWindowLongPtrA(hwnd, GWL_HINSTANCE) == (LONG_PTR)instance);
    put_long("parent", (QWORD)GetWindowLongPtrA(hwnd, GWL_HWNDPARENT));
    put_long("id", (QWORD)GetWindowLongPtrA(hwnd, GWL_ID));
    put_long("style.same", (QWORD)SetWindowLongPtrA(hwnd, GWL_STYLE, GetWindowLongPtrA(hwnd, GWL_STYLE)));
}

static void child(HWND parent, HINSTANCE instance) {
    HWND hwnd = CreateWindowExA(0, "x64longs", "child", WS_CHILD, 1, 2, 30, 20, parent, (void *)7, instance, 0);
    line("child.created", hwnd != 0);
    put_long("child.id", (QWORD)GetWindowLongPtrA(hwnd, GWL_ID));
    line("child.parent", GetWindowLongPtrW(hwnd, GWL_HWNDPARENT) == (LONG_PTR)parent);
    put_long("child.id.set", (QWORD)SetWindowLongPtrA(hwnd, GWL_ID, (LONG_PTR)0x100000009LL));
    put_long("child.id.wide", (QWORD)GetWindowLongPtrW(hwnd, GWL_ID));
    line("child.id.long", (DWORD)GetWindowLongA(hwnd, GWL_ID));
    line("child.id.long.set", (DWORD)SetWindowLongA(hwnd, GWL_ID, 11));
    put_long("child.id.after", (QWORD)GetWindowLongPtrA(hwnd, GWL_ID));
    DestroyWindow(hwnd);
}

static void subclass(HWND hwnd) {
    line("proc.first", GetWindowLongPtrA(hwnd, GWL_WNDPROC) == (LONG_PTR)procedure);
    line("proc.old", SetWindowLongPtrA(hwnd, GWL_WNDPROC, (LONG_PTR)replaced) == (LONG_PTR)procedure);
    line("proc.now", GetWindowLongPtrA(hwnd, GWL_WNDPROC) == (LONG_PTR)replaced);
    put_long("proc.answer", (QWORD)SendMessageA(hwnd, WM_APP, 41, 0));
    line("proc.back", SetWindowLongPtrA(hwnd, GWL_WNDPROC, (LONG_PTR)procedure) == (LONG_PTR)replaced);
    put_long("proc.answer.back", (QWORD)SendMessageA(hwnd, WM_APP, 41, 0));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    HINSTANCE instance = GetModuleHandleA(0);
    static WNDCLASSA wc;
    wc.proc = procedure;
    wc.instance = instance;
    wc.window_extra = 16;
    wc.class_name = "x64longs";
    line("registered", RegisterClassA(&wc) != 0);
    HWND hwnd = CreateWindowExA(0, "x64longs", "title", WS_POPUP, 10, 20, 300, 200, 0, 0, instance, 0);
    line("created", hwnd != 0);
    user_data(hwnd);
    extra(hwnd);
    named(hwnd, instance);
    child(hwnd, instance);
    subclass(hwnd);
    DestroyWindow(hwnd);
    SetLastError(0);
    put_long("gone", (QWORD)GetWindowLongPtrA(hwnd, GWL_USERDATA));
    line("gone.error", GetLastError());
    line("unregistered", UnregisterClassA("x64longs", instance));
    ExitProcess(42);
}
