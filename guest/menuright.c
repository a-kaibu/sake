/*
 * 右寄せ (MF_HELP = MFT_RIGHTJUSTIFY) の項目を持つメニューの行を、隠れたウィンドウの上に並べる (user32 の AppendMenuA・
 * CreateWindowExA・GetMenuItemRect)。
 *
 * - <名前>.<位置>: 並べた項目の長方形 (ウィンドウの左上から)。<名前>.client: クライアントの長方形の大きさ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);

#define OVERLAPPED 0x00CF0000u
#define MF_HELP 0x4000u
#define CLASS_NAME "SakeMenuRight"

static HINSTANCE instance;

static void bar(const char *name, int width, int count, const char *const *texts, DWORD rights) {
    HMENU menu = CreateMenu();
    HWND hwnd;
    RECT window, rect;
    int i;
    for (i = 0; i < count; i++)
        AppendMenuA(menu, (rights >> i & 1u) ? MF_HELP : 0u, (UINT_PTR)(100 + i), texts[i]);
    hwnd = CreateWindowExA(0, CLASS_NAME, "right", OVERLAPPED, 10, 20, width, 200, NULL, menu, instance, NULL);
    GetWindowRect(hwnd, &window);
    for (i = 0; i < count; i++) {
        GetMenuItemRect(hwnd, menu, (UINT)i, &rect);
        put(name);
        put(".");
        put_hex((DWORD)i);
        put("=");
        put_hex((DWORD)(rect.left - window.left));
        put(",");
        put_hex((DWORD)(rect.top - window.top));
        put(",");
        put_hex((DWORD)(rect.right - window.left));
        put(",");
        put_hex((DWORD)(rect.bottom - window.top));
        put("\r\n");
    }
    GetClientRect(hwnd, &rect);
    put(name);
    put(".client=");
    put_hex((DWORD)rect.right);
    put(",");
    put_hex((DWORD)rect.bottom);
    put("\r\n");
    DestroyWindow(hwnd);
}

static const char *const three[] = {"&File", "&Edit", "&Help"};
static const char *const five[] = {"&File", "&Help", "&Zoom", "&Window", "About"};
static const char *const many[] = {"&File", "&Character!", "&Inventory!", "&Map!", "&Spells", "&Activate", "&Verbs", "&Window", "&Help"};

void entry(void) {
    WNDCLASSA wc;
    instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menuright: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    bar("last", 400, 3, three, 4u);
    bar("first", 400, 3, three, 1u);
    bar("middle", 400, 5, five, 2u);
    bar("two", 400, 5, five, 10u);
    bar("tight", 150, 3, three, 4u);
    bar("wrap", 200, 5, five, 2u);
    bar("lines", 130, 5, five, 2u);
    bar("lines150", 150, 9, many, 2u);
    bar("lines250", 250, 9, many, 8u);
    bar("castle", 640, 9, many, 256u);
    bar("castle400", 400, 9, many, 256u);
    bar("castle300", 300, 9, many, 256u);
    put("menuright: exit\r\n");
    ExitProcess(42);
}
