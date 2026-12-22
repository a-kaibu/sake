/*
 * ゲストのクラスの子ウィンドウを隠れたまま作って壊す縦断シナリオ (user32 の CreateWindowExA・GetWindow・GetParent・GetDlgCtrlID・
 * IsWindowVisible・DestroyWindow)。古い体験版 (7766) は、自分の重なるウィンドウの子に、親のクライアントと同じ大きさの隠れた動画のウィンドウ
 * (様式 0x42000020) を作る。
 *
 * 作る間・壊す間に親と子の手続きに届くメッセージを入れ子の深さをつけて全て書く (guest/winlog.h)。一つ目の子は自分で壊し、二つ目と三つ目の子は
 * 親を壊して一緒に壊す。三つ目の子は WS_VISIBLE で、番号と作成の引数を渡し、手続きが WM_NCCREATE と WM_CREATE を DefWindowProcA に任せる。
 * 四つ目と五つ目の子は WM_NCCREATE・WM_CREATE で断る。
 */
#include "winlog.h"

IMPORT HICON WINAPI LoadIconA(HINSTANCE instance, LPCSTR name);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);

#define WS_PARENT 0x02CF0000u
#define WS_MOVIE 0x42000020u
#define BLACK_BRUSH 4

static HINSTANCE module;
static UINT refused;

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    if (refused != 0 && msg == refused) {
        LRESULT result = msg == WM_CREATE ? -1 : 0;
        enter(hwnd, msg, wparam, lparam);
        SetLastError(777);
        leave(hwnd, msg, lparam, result);
        return result;
    }
    return log_proc(hwnd, msg, wparam, lparam);
}

static HWND child(HWND parent, int slot, const char *name, DWORD style, int x, int y, int cx, int cy, DWORD id, DWORD param) {
    HWND window;
    call_begin(name);
    name_next(slot, name);
    window = CreateWindowExA(0, "SakeMovie", NULL, style, x, y, cx, cy, parent, (HMENU)id, module, (LPVOID)param);
    call_end(name, window != NULL);
    return window;
}

void entry(void) {
    WNDCLASSA wc;
    RECT rect;
    HWND parent;
    HWND first;
    HWND second;
    HWND third;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childwin: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = LoadIconA(NULL, (LPCSTR)32512);
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(BLACK_BRUSH);
    wc.menu_name = NULL;
    wc.class_name = "SakeParent";
    put_value("class.parent", RegisterClassA(&wc) != 0);
    put("\r\n");
    wc.icon = NULL;
    wc.class_name = "SakeMovie";
    put_value("class.child", RegisterClassA(&wc) != 0);
    put("\r\n");
    parent = CreateWindowExA(0, "SakeParent", "SakeParent", WS_PARENT, 100, 60, 640, 480, NULL, NULL, module, NULL);
    watch(0, parent, "parent");
    drain();
    GetClientRect(parent, &rect);
    logging = 1;
    first = child(parent, 1, "first", WS_MOVIE, 0, 0, rect.right, rect.bottom, 0, 0);
    put_family("first", first);
    put_value("first.id", (DWORD)GetDlgCtrlID(first));
    put("\r\n");
    second = child(parent, 2, "second", WS_MOVIE, 10, 20, 100, 50, 7, 0);
    put_family("second", second);
    third = child(parent, 3, "third", 0x50000000u, -5, 30, 60, 40, 0x12345, 0x55);
    put_family("third", third);
    put_family("parent", parent);
    refused = WM_NCCREATE;
    child(parent, 4, "nocreate", WS_MOVIE, 1, 2, 3, 4, 9, 0);
    refused = WM_CREATE;
    child(parent, 5, "refuse", WS_MOVIE, 1, 2, 3, 4, 9, 0);
    refused = 0;
    put_family("parent", parent);
    drain();
    call_begin("destroy.first");
    call_end("destroy.first", (DWORD)DestroyWindow(first));
    put_family("parent", parent);
    call_begin("destroy.parent");
    call_end("destroy.parent", (DWORD)DestroyWindow(parent));
    put_value("alive second", (DWORD)IsWindow(second));
    put_value(" third", (DWORD)IsWindow(third));
    put_value(" parent", (DWORD)IsWindow(parent));
    put("\r\n");
    drain();
    put("childwin: end\r\n");
    ExitProcess(42);
}
