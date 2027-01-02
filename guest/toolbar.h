/*
 * comctl32 の ToolbarWindow32 を、7-Zip File Manager の使い方 (CreateWindowExW で 0x50000B00、TB_BUTTONSTRUCTSIZE、
 * TB_SETIMAGELIST、TB_ADDBUTTONSW、TB_AUTOSIZE、TB_GETMAXSIZE) で作り、隠れた親の下の様式・長方形・
 * ボタンの大きさ・親へ届いたメッセージを問う。guest/toolbar.c は版 5.82、guest/toolbar6.c は版 6 の manifest を持つ。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);
IMPORT void *WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);

typedef __INTPTR_TYPE__ INT_PTR;
typedef __UINTPTR_TYPE__ UINT_PTR;
typedef unsigned char BYTE;

typedef struct {
    UINT style;
    WNDPROC lpfnWndProc;
    int cbClsExtra;
    int cbWndExtra;
    HINSTANCE hInstance;
    HICON hIcon;
    HCURSOR hCursor;
    HBRUSH hbrBackground;
    const unsigned short *lpszMenuName;
    const unsigned short *lpszClassName;
} WNDCLASSW;

IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT ATOM WINAPI RegisterClassW(const WNDCLASSW *class_info);
IMPORT HINSTANCE WINAPI GetModuleHandleW(const unsigned short *name);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

#define TB_BUTTONCOUNT 0x418u
#define TB_GETITEMRECT 0x41Du
#define TB_BUTTONSTRUCTSIZE 0x41Eu
#define TB_AUTOSIZE 0x421u
#define TB_GETROWS 0x428u
#define TB_SETIMAGELIST 0x430u
#define TB_GETIMAGELIST 0x431u
#define TB_GETSTYLE 0x439u
#define TB_GETBUTTONSIZE 0x43Au
#define TB_GETTEXTROWS 0x43Du
#define TB_ADDBUTTONSW 0x444u
#define TB_GETMAXSIZE 0x453u
#define TB_GETEXTENDEDSTYLE 0x455u
#define TB_GETPADDING 0x456u

typedef struct {
    int bitmap;
    int command;
    BYTE state;
    BYTE style;
    BYTE reserved[sizeof(void *) == 8 ? 6 : 2];
    UINT_PTR data;
    INT_PTR string;
} TBBUTTON_;

static const unsigned short PARENT_CLASS[] = {'S', 'a', 'k', 'e', 'B', 'a', 'r', 0};
static const unsigned short BAR_CLASS[] = {'T', 'o', 'o', 'l', 'b', 'a', 'r', 'W', 'i', 'n', 'd', 'o', 'w', '3', '2', 0};
static const unsigned short ADD_TEXT[] = {'A', 'd', 'd', 0};
static const unsigned short LONG_TEXT[] = {'E', 'x', 't', 'r', 'a', 'c', 't', 0};
static HWND owner;
static int logging;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && (msg == 0x4Eu || msg == 0x55u || msg == 0x210u || msg == 0x111u)) {
        put("  parent");
        put_value(" msg", msg);
        if (msg == 0x4Eu) {
            put_value(" code", ((const DWORD *)lparam)[sizeof(void *) == 8 ? 4 : 2]);
        } else {
            put_value(" lparam", msg == 0x55u ? (DWORD)lparam : 0);
        }
        put("\r\n");
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static void rect_line(const char *name, const RECT *rect) {
    put(name);
    put_value(" left", (DWORD)rect->left);
    put_value(" top", (DWORD)rect->top);
    put_value(" right", (DWORD)rect->right);
    put_value(" bottom", (DWORD)rect->bottom);
    put("\r\n");
}

/* 親のクライアント座標の窓の長方形、クライアントの長方形、様式、TB_GET* の答え。 */
static void report(const char *name, HWND bar) {
    RECT rect;
    POINT origin;
    int count, index;
    DWORD size;

    put(name);
    put("\r\n");
    origin.x = 0;
    origin.y = 0;
    ClientToScreen(owner, &origin);
    GetWindowRect(bar, &rect);
    rect.left -= origin.x;
    rect.right -= origin.x;
    rect.top -= origin.y;
    rect.bottom -= origin.y;
    rect_line(" window", &rect);
    GetClientRect(bar, &rect);
    rect_line(" client", &rect);
    put_value(" style", (DWORD)GetWindowLongW(bar, -16));
    put_value(" exstyle", (DWORD)GetWindowLongW(bar, -20));
    put_value(" tbstyle", (DWORD)SendMessageW(bar, TB_GETSTYLE, 0, 0));
    put_value(" tbex", (DWORD)SendMessageW(bar, TB_GETEXTENDEDSTYLE, 0, 0));
    put("\r\n");
    size = (DWORD)SendMessageW(bar, TB_GETBUTTONSIZE, 0, 0);
    put_value(" button", size);
    put_value(" padding", (DWORD)SendMessageW(bar, TB_GETPADDING, 0, 0));
    put_value(" textrows", (DWORD)SendMessageW(bar, TB_GETTEXTROWS, 0, 0));
    put_value(" rows", (DWORD)SendMessageW(bar, TB_GETROWS, 0, 0));
    put_value(" font", SendMessageW(bar, 0x31u, 0, 0) != 0);
    put("\r\n");
    count = (int)SendMessageW(bar, TB_BUTTONCOUNT, 0, 0);
    put_value(" count", (DWORD)count);
    rect.left = rect.top = rect.right = rect.bottom = 0;
    put_value(" maxsize", (DWORD)SendMessageW(bar, TB_GETMAXSIZE, 0, (LPARAM)&rect));
    put_value(" cx", (DWORD)rect.left);
    put_value(" cy", (DWORD)rect.top);
    put("\r\n");
    for (index = 0; index < count; index++) {
        rect.left = rect.top = rect.right = rect.bottom = 0;
        put_value(" item", (DWORD)SendMessageW(bar, TB_GETITEMRECT, (WPARAM)index, (LPARAM)&rect));
        rect_line("", &rect);
    }
}

static void fill(TBBUTTON_ *buttons, const unsigned short *first, const unsigned short *second) {
    int index;
    for (index = 0; index < 4; index++) {
        buttons[index].bitmap = 0;
        buttons[index].command = 100 + index;
        buttons[index].state = 4;
        buttons[index].style = 0;
        buttons[index].reserved[0] = 0;
        buttons[index].reserved[1] = 0;
        buttons[index].data = 0;
        buttons[index].string = (INT_PTR)first;
    }
    buttons[1].string = (INT_PTR)second;
    buttons[2].style = 1; /* BTNS_SEP */
    buttons[2].string = 0;
}

/* 7-Zip File Manager の順で作る。`image` はボタンの画像の大きさ (0 なら画像の並びを渡さない)。 */
/* 7-Zip File Manager はボタンを無効にする (TB_ENABLEBUTTON)。 */
static void enabled(HWND bar, const char *name, int command, int on) {
    put(name);
    put_value(" enable", (DWORD)SendMessageW(bar, 0x401u, (WPARAM)command, (LPARAM)on));
    put_value(" enabled", (DWORD)SendMessageW(bar, 0x409u, (WPARAM)command, 0));
    put_value(" state", (DWORD)SendMessageW(bar, 0x412u, (WPARAM)command, 0));
    put("\r\n");
}

static void scenario(const char *name, DWORD style, int image, const unsigned short *first, const unsigned short *second) {
    TBBUTTON_ buttons[4];
    HWND bar;

    put("== ");
    put(name);
    put("\r\n");
    logging = 1;
    bar = CreateWindowExW(0, BAR_CLASS, 0, style, 0, 0, 0, 0, owner, 0, GetModuleHandleW(0), 0);
    report("created", bar);
    put_value("class style", GetClassLongA(bar, -26));
    put("\r\n");
    put_value("structsize", (DWORD)SendMessageW(bar, TB_BUTTONSTRUCTSIZE, sizeof(TBBUTTON_), 0));
    if (image) {
        put_value(" setimagelist", (DWORD)SendMessageW(bar, TB_SETIMAGELIST, 0, (LPARAM)ImageList_Create(image, image, 0x21, 0, 1)));
    }
    put("\r\n");
    report("imagelist", bar);
    fill(buttons, first, second);
    put_value(" add", (DWORD)SendMessageW(bar, TB_ADDBUTTONSW, 4, (LPARAM)buttons));
    put("\r\n");
    report("added", bar);
    put_value("autosize", (DWORD)SendMessageW(bar, TB_AUTOSIZE, 0, 0));
    put("\r\n");
    report("autosized", bar);
    enabled(bar, "off", 100, 0);
    enabled(bar, "off.again", 100, 0);
    enabled(bar, "on", 100, 1);
    enabled(bar, "off.sep", 102, 0);
    enabled(bar, "none", 999, 0);
    logging = 0;
    DestroyWindow(bar);
}

static void run(void) {
    static const DWORD controls[2] = {8, 4};
    WNDCLASSW window_class;

    put_value("init", (DWORD)InitCommonControlsEx(controls));
    put("\r\n");
    window_class.style = 0;
    window_class.lpfnWndProc = proc;
    window_class.cbClsExtra = 0;
    window_class.cbWndExtra = 0;
    window_class.hInstance = GetModuleHandleW(0);
    window_class.hIcon = 0;
    window_class.hCursor = 0;
    window_class.hbrBackground = 0;
    window_class.lpszMenuName = 0;
    window_class.lpszClassName = PARENT_CLASS;
    RegisterClassW(&window_class);
    owner = CreateWindowExW(0, PARENT_CLASS, 0, 0x00CF0000u, 0, 0, 600, 400, 0, 0, window_class.hInstance, 0);
    scenario("flat text image24", 0x50000B00u, 24, ADD_TEXT, LONG_TEXT);
    scenario("flat image24", 0x50000B00u, 24, 0, 0);
    scenario("flat text image48", 0x50000B00u, 48, ADD_TEXT, LONG_TEXT);
    scenario("flat rebar child", 0x50000944u, 24, ADD_TEXT, LONG_TEXT);
    scenario("plain", 0x50000000u, 0, 0, 0);
    DestroyWindow(owner);
}
