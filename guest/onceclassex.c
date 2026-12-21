/*
 * プロセスで最初の GetSystemMetrics の準備 (最後のエラーを 0 にする) を、RegisterClassExA と GetClassInfoA が済ませない
 * かの縦断シナリオ (user32)。古いゲームは WNDCLASSEXA を登録して、GetClassInfoA で確かめてからウィンドウを作る。
 *
 * 最後のエラーを 1234 にして RegisterClassExA・GetClassInfoA を呼び、各々の後の最後のエラーを書く。次に
 * GetSystemMetrics(SM_CXSCREEN) (プロセスで最初の呼び出しの準備がまだなら最後のエラーが 0 になる) と AdjustWindowRect
 * (最初の SM_CXSIZE の準備がまだなら最後のエラーが 0 になる) の後の最後のエラーを書く。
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
IMPORT BOOL WINAPI AdjustWindowRect(RECT *rect, DWORD style, BOOL menu);
IMPORT int WINAPI GetSystemMetrics(int index);

#define WS_CAPTIONED_POPUP 0x82CA0000u
#define MARK 1234u
#define CLASS_NAME "SakeOnceClassEx"

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    WNDCLASSEXA wc;
    WNDCLASSA info;
    RECT rect;
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("onceclassex: start\r\n");
    wc.size = sizeof wc;
    wc.style = 3;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    wc.icon_small = NULL;
    SetLastError(MARK);
    put_value("register", (DWORD)(RegisterClassExA(&wc) != 0));
    SetLastError(MARK);
    put_value("info", (DWORD)(GetClassInfoA(instance, CLASS_NAME, &info) != 0));
    SetLastError(MARK);
    put_value("screen", (DWORD)(GetSystemMetrics(0) > 0));
    rect.left = 0;
    rect.top = 0;
    rect.right = 640;
    rect.bottom = 480;
    SetLastError(MARK);
    put_value("adjust", (DWORD)AdjustWindowRect(&rect, WS_CAPTIONED_POPUP, FALSE));
    put("onceclassex: exit\r\n");
    ExitProcess(42);
}
