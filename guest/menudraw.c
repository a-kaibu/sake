/*
 * 開いたメニューのウィンドウの様子。TrackPopupMenu で開き、WM_ENTERIDLE で、ウィンドウの様式と長方形、項目の長方形、
 * 画面の画素を書く。下のキーで選択を動かすたびに画素を書き直し、台本が尽きれば Escape で閉じる。
 */
#include "out.h"
#include "input.h"

#define CLASS_NAME "SakeMenuDraw"
#define MF_STRING 0x0000u
#define MF_GRAYED 0x0001u
#define MF_CHECKED 0x0008u
#define MF_POPUP 0x0010u
#define MF_SEPARATOR 0x0800u
#define TPM_RETURNCMD 0x0100u
#define VK_DOWN 0x28u
#define VK_RIGHT 0x27u
#define VK_ESCAPE 0x1Bu

typedef void *HDC;

IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI AppendMenuA(HMENU menu, UINT flags, UINT_PTR id, LPCSTR text);
IMPORT BOOL WINAPI SetMenuDefaultItem(HMENU menu, UINT item, UINT by_position);
IMPORT BOOL WINAPI GetMenuItemRect(HWND hwnd, HMENU menu, UINT item, RECT *rect);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI TrackPopupMenu(HMENU menu, UINT flags, int x, int y, int reserved, HWND owner, const RECT *rect);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HWND WINAPI GetCapture(void);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI FindWindowA(LPCSTR class_name, LPCSTR title);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT void *WINAPI GetStockObject(int object);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT DWORD WINAPI GetPixel(HDC dc, int x, int y);

IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);

static HWND window;
static HMENU shown;
static const char *script;
static int step;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put_value(" left", (DWORD)rect->left);
    put_value(" top", (DWORD)rect->top);
    put_value(" right", (DWORD)rect->right);
    put_value(" bottom", (DWORD)rect->bottom);
    put("\r\n");
}

static void key(WORD vk) {
    static INPUT inputs[2];
    inputs[0].type = INPUT_KEYBOARD;
    inputs[0].u.ki.vk = vk;
    inputs[0].u.ki.scan = 0;
    inputs[0].u.ki.flags = 0;
    inputs[1] = inputs[0];
    inputs[1].u.ki.flags = KEYEVENTF_KEYUP;
    SendInput(2, inputs, sizeof(INPUT));
}

static void put_short(DWORD value, int digits) {
    static char text[9];
    int i;
    for (i = digits - 1; i >= 0; i--) {
        text[i] = "0123456789abcdef"[value & 15u];
        value >>= 4;
    }
    text[digits] = 0;
    put(text);
}

/* 画面の長方形の画素を、行ごとに「長さ:色」の列で書く。前の行と同じ行は「=」だけを書く。 */
static void pixels(const RECT *rect) {
    static DWORD rows[2][640];
    int width = rect->right - rect->left;
    int y;
    int which = 0;
    HDC screen = GetDC(NULL);
    if (width > 640) {
        width = 640;
    }
    for (y = rect->top; y < rect->bottom; y++) {
        int x;
        int same = y > rect->top;
        for (x = 0; x < width; x++) {
            rows[which][x] = GetPixel(screen, rect->left + x, y);
            if (same && rows[which][x] != rows[1 - which][x]) {
                same = 0;
            }
        }
        put_short((DWORD)(y - rect->top), 3);
        if (same) {
            put("=");
        } else {
            int start = 0;
            for (x = 1; x <= width; x++) {
                if (x == width || rows[which][x] != rows[which][start]) {
                    put(" ");
                    put_short((DWORD)(x - start), 3);
                    put(":");
                    put_short(rows[which][start], 6);
                    start = x;
                }
            }
        }
        put("\r\n");
        which = 1 - which;
    }
    ReleaseDC(NULL, screen);
}

static void describe(HWND menu_window) {
    RECT rect;
    UINT i;
    put_value("style", (DWORD)GetWindowLongA(menu_window, -16));
    put_value(" exstyle", (DWORD)GetWindowLongA(menu_window, -20));
    put_value(" classstyle", GetClassLongA(menu_window, -26));
    put_value(" owner", GetWindow(menu_window, 4u) == window ? 1u : GetWindow(menu_window, 4u) == NULL ? 0u : 2u);
    put_value(" visible", (DWORD)IsWindowVisible(menu_window));
    put_value(" capture", GetCapture() == window ? 1u : GetCapture() == menu_window ? 2u : 0u);
    put_value(" focus", GetFocus() == window ? 1u : GetFocus() == menu_window ? 2u : 0u);
    put_value(" active", GetActiveWindow() == window ? 1u : GetActiveWindow() == menu_window ? 2u : 0u);
    put_value(" found", FindWindowA("#32768", NULL) == menu_window ? 1u : 0u);
    put("\r\n");
    GetWindowRect(menu_window, &rect);
    put_rect("window", &rect);
    GetClientRect(menu_window, &rect);
    put_rect("client", &rect);
    for (i = 0; i < (UINT)GetMenuItemCount(shown); i++) {
        if (GetMenuItemRect(NULL, shown, i, &rect)) {
            put_rect("item", &rect);
        }
    }
}

static void act(HWND menu_window) {
    RECT rect;
    char next = script[step];
    GetWindowRect(menu_window, &rect);
    if (step == 0) {
        describe(menu_window);
    }
    Sleep(300);
    put("pixels\r\n");
    pixels(&rect);
    if (next == 'd') {
        step++;
        put("down\r\n");
        key(VK_DOWN);
    } else if (next == 'r') {
        step++;
        put("right\r\n");
        key(VK_RIGHT);
    } else {
        put("escape\r\n");
        key(VK_ESCAPE);
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == 0x0121u && wparam == 2u && lparam != 0) {
        act((HWND)lparam);
        return 0;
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

static void open(const char *name, HMENU menu, const char *actions) {
    put("== ");
    put(name);
    put("\r\n");
    shown = menu;
    script = actions;
    step = 0;
    TrackPopupMenu(menu, TPM_RETURNCMD, 100, 100, 0, window, NULL);
    pump();
}

void entry(void) {
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc = {0};
    HMENU plain;
    HMENU marks;
    HMENU child;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menudraw: start\r\n");
    take_last_input();
    SetCursorPos(900, 700);
    wc.proc = proc;
    wc.instance = module;
    wc.background = GetStockObject(0);
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    window = CreateWindowExA(8, CLASS_NAME, "Menu", 0x00CF0000u, 40, 40, 420, 300, NULL, NULL, module, NULL);
    ShowWindow(window, SW_SHOW);
    SetForegroundWindow(window);
    UpdateWindow(window);
    pump();
    plain = CreatePopupMenu();
    AppendMenuA(plain, MF_STRING, 101u, "&Open");
    AppendMenuA(plain, MF_STRING, 102u, "E&xit");
    marks = CreatePopupMenu();
    child = CreatePopupMenu();
    AppendMenuA(child, MF_STRING, 201u, "One");
    AppendMenuA(marks, MF_STRING, 103u, "&Save\tCtrl+S");
    AppendMenuA(marks, MF_SEPARATOR, 0, NULL);
    AppendMenuA(marks, MF_GRAYED, 104u, "Grayed");
    AppendMenuA(marks, MF_CHECKED, 105u, "Checked");
    AppendMenuA(marks, MF_POPUP, (UINT_PTR)child, "More");
    AppendMenuA(marks, MF_STRING, 106u, "Default");
    SetMenuDefaultItem(marks, 106u, 0);
    open("plain", plain, "d");
    open("marks", marks, "dddr");
    leave_keyboard_last();
    put("menudraw: end\r\n");
    ExitProcess(0);
}
