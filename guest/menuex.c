/*
 * TrackPopupMenuEx。開いたメニューの一つ目の項目の長方形を、指した点からの位置で書き、キーで取り消す。避ける長方形の
 * 場所と TPM_VERTICAL を変え、構造体の大きさの欄の違う呼び出しと NULL の構造体の戻り値と最後のエラーも書く。
 */
#include "out.h"
#include "input.h"

#define CLASS_NAME "SakeMenuEx"
#define TPM_RIGHTALIGN 0x0008u
#define TPM_BOTTOMALIGN 0x0020u
#define TPM_VERTICAL 0x0040u
#define TPM_RETURNCMD 0x0100u
#define TPM_NONOTIFY 0x0080u
#define VK_ESCAPE 0x1Bu
#define MARK 1234u

typedef struct {
    UINT size;
    RECT exclude;
} TPMPARAMS;

IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT BOOL WINAPI TrackPopupMenuEx(HMENU menu, UINT flags, int x, int y, HWND owner, const TPMPARAMS *params);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT void *WINAPI GetStockObject(int object);

static HMENU menu;
static int anchor_x, anchor_y;
static int sent;

static void value(const char *name, DWORD number) {
    put(" ");
    put(name);
    put("=");
    put_hex(number);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0121u && wparam == 2 && !sent) { /* WM_ENTERIDLE (MSGF_MENU) */
        static INPUT inputs[2];
        RECT rect;
        sent = 1;
        if (GetMenuItemRect(NULL, menu, 0, &rect)) {
            put("item");
            value("x", (DWORD)(rect.left - anchor_x));
            value("y", (DWORD)(rect.top - anchor_y));
            value("w", (DWORD)(rect.right - rect.left));
            value("h", (DWORD)(rect.bottom - rect.top));
            put("\r\n");
        }
        inputs[0].type = INPUT_KEYBOARD;
        inputs[0].u.ki.vk = VK_ESCAPE;
        inputs[1] = inputs[0];
        inputs[1].u.ki.flags = KEYEVENTF_KEYUP;
        SendInput(2, inputs, sizeof(INPUT));
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void pump(void) {
    MSG msg;
    int quiet = 0;
    while (quiet < 5) {
        if (PeekMessageA(&msg, NULL, 0, 0, 1u)) {
            DispatchMessageA(&msg);
            quiet = 0;
        } else {
            Sleep(40);
            quiet++;
        }
    }
}

static HWND window;

/* 指した点 (x, y) と、そこからの避ける長方形 (ex) で開く。use が 0 なら構造体は NULL。 */
static void popup(const char *name, UINT flags, int x, int y, int use, UINT size, int l, int t, int r, int b) {
    TPMPARAMS params;
    BOOL result;
    DWORD error;
    put("== ");
    put(name);
    put("\r\n");
    anchor_x = x;
    anchor_y = y;
    sent = 0;
    params.size = size;
    params.exclude.left = x + l;
    params.exclude.top = y + t;
    params.exclude.right = x + r;
    params.exclude.bottom = y + b;
    SetLastError(MARK);
    result = TrackPopupMenuEx(menu, flags, x, y, window, use ? &params : NULL);
    error = GetLastError();
    put("result");
    value("answer", (DWORD)result);
    value("error", error);
    put("\r\n");
    pump();
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0};
    UINT flags = TPM_RETURNCMD;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menuex: start\r\n");
    take_last_input();
    SetCursorPos(900, 700);
    wc.proc = proc;
    wc.instance = module;
    wc.cursor = LoadCursorA(NULL, (LPCSTR)32512);
    wc.background = GetStockObject(0);
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    menu = CreatePopupMenu();
    AppendMenuA(menu, 0, 101u, "Open");
    AppendMenuA(menu, 0, 102u, "Exit");
    window = CreateWindowExA(8, CLASS_NAME, "Menu", 0x00400000u, 40, 40, 420, 240, NULL, NULL, module, NULL);
    ShowWindow(window, SW_SHOW);
    SetForegroundWindow(window);
    UpdateWindow(window);
    pump();
    popup("no_params", flags, 300, 300, 0, 20, 0, 0, 0, 0);
    popup("outside", flags, 300, 300, 1, 20, -200, -100, -100, -50);
    popup("over_point", flags, 300, 300, 1, 20, -10, -10, 30, 20);
    popup("over_point_vertical", flags | TPM_VERTICAL, 300, 300, 1, 20, -10, -10, 30, 20);
    popup("below", flags, 300, 300, 1, 20, -10, 10, 40, 30);
    popup("below_vertical", flags | TPM_VERTICAL, 300, 300, 1, 20, -10, 10, 40, 30);
    popup("right", flags, 300, 300, 1, 20, 20, -5, 60, 60);
    popup("right_vertical", flags | TPM_VERTICAL, 300, 300, 1, 20, 20, -5, 60, 60);
    popup("wide", flags, 300, 300, 1, 20, -250, -5, 250, 15);
    popup("tall_vertical", flags | TPM_VERTICAL, 300, 300, 1, 20, -5, -250, 15, 250);
    popup("corner_flags", flags | TPM_RIGHTALIGN | TPM_BOTTOMALIGN, 300, 300, 1, 20, -30, -20, 10, 10);
    popup("corner_flags_vertical", flags | TPM_RIGHTALIGN | TPM_BOTTOMALIGN | TPM_VERTICAL, 300, 300, 1, 20, -30, -20, 10, 10);
    popup("empty_exclude", flags, 300, 300, 1, 20, 0, 0, 0, 0);
    popup("size_0", flags, 300, 300, 1, 0, -10, -10, 30, 20);
    popup("size_24", flags, 300, 300, 1, 24, -10, -10, 30, 20);
    popup("notify", 0, 300, 300, 1, 20, -10, -10, 30, 20);
    {
        /* 画面の端の近く。避けた先が画面に入らないときの置き方。 */
        int width = GetSystemMetrics(0), height = GetSystemMetrics(1);
        popup("edge_right", flags, width - 150, 300, 1, 20, -10, -10, 100, 60);
        popup("edge_right_vertical", flags | TPM_VERTICAL, width - 150, 300, 1, 20, -10, -10, 100, 60);
        popup("edge_bottom", flags, 300, height - 70, 1, 20, -10, -10, 40, 60);
        popup("edge_bottom_vertical", flags | TPM_VERTICAL, 300, height - 70, 1, 20, -10, -10, 40, 60);
        popup("edge_corner_point", flags, width - 40, height - 30, 1, 20, -10, -10, 10, 10);
        popup("edge_corner_point_vertical", flags | TPM_VERTICAL, width - 40, height - 30, 1, 20, -10, -10, 10, 10);
        popup("edge_left", flags | TPM_RIGHTALIGN, 60, 300, 1, 20, -80, -10, 10, 60);
    }
    leave_keyboard_last();
    put("menuex: end\r\n");
    ExitProcess(42);
}
