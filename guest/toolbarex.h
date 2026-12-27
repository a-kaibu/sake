/*
 * comctl32 の CreateToolbarEx を、7-Zip File Manager の使い方 (一つのボタン、システムの表示の画像、大きさ 0) と標準の画像で
 * 呼び、様式・長方形・ボタンと画像の大きさ・画像の並びを問う。guest/toolbarex.c は版 5.82、guest/toolbarex6.c は版 6 の
 * manifest を持つ。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);
IMPORT void *WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);

typedef int INT_PTR;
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
#define TB_GETBUTTON 0x417u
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
    BYTE reserved[2];
    DWORD data;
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
            put_value(" code", ((const DWORD *)lparam)[2]);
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

IMPORT BOOL WINAPI ImageList_GetIconSize(void *list, int *cx, int *cy);
IMPORT int WINAPI ImageList_GetImageCount(void *list);
IMPORT HWND WINAPI CreateToolbarEx(HWND parent, DWORD style, UINT id, int bitmaps, HINSTANCE instance, UINT_PTR bitmap,
                                   const void *buttons, int count, int button_cx, int button_cy, int bitmap_cx,
                                   int bitmap_cy, UINT size);

/* CreateToolbarEx で作った帯の、最初のボタンと画像の並び。 */
static void made(const char *name, HWND bar) {
    TBBUTTON_ got;
    void *list;
    int cx = 0, cy = 0;

    report(name, bar);
    list = (void *)SendMessageW(bar, TB_GETIMAGELIST, 0, 0);
    put_value("list", list != 0);
    put_value(" images", (DWORD)ImageList_GetImageCount(list));
    put_value(" icon", (DWORD)ImageList_GetIconSize(list, &cx, &cy));
    put_value(" cx", (DWORD)cx);
    put_value(" cy", (DWORD)cy);
    put("\r\n");
    got.bitmap = got.command = got.data = got.string = 0;
    got.state = got.style = 0;
    put_value("getbutton", (DWORD)SendMessageW(bar, TB_GETBUTTON, 0, (LPARAM)&got));
    put_value(" bitmap", (DWORD)got.bitmap);
    put_value(" command", (DWORD)got.command);
    put_value(" state", got.state);
    put_value(" style", got.style);
    put("\r\n");
}

static void scenario(const char *name, DWORD style, int bitmaps, UINT_PTR bitmap) {
    TBBUTTON_ dummy = {8, 100, 4, 0, {0, 0}, 0, 0};
    HWND bar;

    put("== ");
    put(name);
    put("\r\n");
    logging = 1;
    bar = CreateToolbarEx(owner, style, 3, bitmaps, (HINSTANCE)-1, bitmap, &dummy, 1, 0, 0, 0, 0, sizeof(TBBUTTON_));
    made("created", bar);
    put_value("autosize", (DWORD)SendMessageW(bar, TB_AUTOSIZE, 0, 0));
    put("\r\n");
    report("autosized", bar);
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
    scenario("7-Zip rebar", 0x50000944u, 11, 4);
    scenario("7-Zip plain", 0x50000000u, 11, 4);
    scenario("standard small", 0x50000000u, 15, 0);
    DestroyWindow(owner);
}
