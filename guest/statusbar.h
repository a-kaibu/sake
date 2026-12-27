/*
 * 状態の帯 (msctls_statusbar32) を 7-Zip File Manager の順 (CreateStatusWindowW、SB_SETPARTS、SB_SETTEXTW、親の大きさが
 * 変わったときの WM_SIZE) で使い、親への知らせ、窓とクライアントの長方形、区画、枠、文字を問うゲスト。guest/statusbar.c は版 5.82、
 * guest/statusbar6.c は版 6 の manifest を持つ。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT ATOM WINAPI RegisterClassW(const void *class_info);
IMPORT HWND WINAPI CreateStatusWindowW(LONG style, const unsigned short *text, HWND parent, UINT id);
IMPORT HINSTANCE WINAPI GetModuleHandleW(const unsigned short *name);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex_style, const unsigned short *class_name, const unsigned short *name, DWORD style,
                                   int x, int y, int cx, int cy, HWND parent, HMENU menu, HINSTANCE instance, LPVOID param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int cx, int cy, BOOL repaint);

#define SB_SETPARTS_ 0x404u
#define SB_GETPARTS_ 0x406u
#define SB_GETBORDERS_ 0x407u
#define SB_GETRECT_ 0x40Au
#define SB_SETTEXTW_ 0x40Bu
#define SB_GETTEXTLENGTHW_ 0x40Cu
#define SB_GETTEXTW_ 0x40Du
#define SB_ISSIMPLE_ 0x40Eu
#define WM_GETFONT_ 0x31u
#define WM_SIZE_ 0x5u

static const unsigned short PARENT_CLASS[] = {'S', 'a', 'k', 'e', 'S', 't', 'a', 't', 'u', 's', 0};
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
        put_value(" wparam", msg == 0x210u ? (DWORD)wparam & 0xFFFFu : 0);
        put_value(" lparam", msg == 0x55u ? (DWORD)lparam : 0);
        put("\r\n");
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

/* `window` の長方形を `base` のクライアント座標で。 */
static void rect_of(const char *name, HWND window, HWND base) {
    RECT rect;
    POINT origin;
    origin.x = 0;
    origin.y = 0;
    ClientToScreen(base, &origin);
    GetWindowRect(window, &rect);
    put(name);
    put_value(" left", (DWORD)(rect.left - origin.x));
    put_value(" top", (DWORD)(rect.top - origin.y));
    put_value(" right", (DWORD)(rect.right - origin.x));
    put_value(" bottom", (DWORD)(rect.bottom - origin.y));
    put("\r\n");
}

static void report(const char *name, HWND bar) {
    RECT rect;
    int parts[8];
    int borders[3];
    int count;
    int index;
    unsigned short text[64];
    UINT i;

    put(name);
    put("\r\n");
    rect_of(" window", bar, owner);
    GetClientRect(bar, &rect);
    put_value(" client.right", (DWORD)rect.right);
    put_value(" client.bottom", (DWORD)rect.bottom);
    put_value(" style", (DWORD)GetWindowLongW(bar, -16));
    put_value(" exstyle", (DWORD)GetWindowLongW(bar, -20));
    put("\r\n");
    for (index = 0; index < 8; index++) {
        parts[index] = 0;
    }
    count = (int)SendMessageW(bar, SB_GETPARTS_, 8, (LPARAM)parts);
    put_value(" parts", (DWORD)count);
    for (index = 0; index < count && index < 8; index++) {
        put_value(" end", (DWORD)parts[index]);
    }
    put_value(" simple", (DWORD)SendMessageW(bar, SB_ISSIMPLE_, 0, 0));
    borders[0] = borders[1] = borders[2] = -1;
    put_value(" borders", (DWORD)SendMessageW(bar, SB_GETBORDERS_, 0, (LPARAM)borders));
    put_value(" x", (DWORD)borders[0]);
    put_value(" y", (DWORD)borders[1]);
    put_value(" between", (DWORD)borders[2]);
    put("\r\n");
    for (index = 0; index < count && index < 8; index++) {
        DWORD length;
        rect.left = rect.top = rect.right = rect.bottom = 0;
        put_value(" rect", (DWORD)SendMessageW(bar, SB_GETRECT_, (WPARAM)index, (LPARAM)&rect));
        put_value(" left", (DWORD)rect.left);
        put_value(" top", (DWORD)rect.top);
        put_value(" right", (DWORD)rect.right);
        put_value(" bottom", (DWORD)rect.bottom);
        for (i = 0; i < 64; i++) {
            ((volatile unsigned short *)text)[i] = 0;
        }
        length = (DWORD)SendMessageW(bar, SB_GETTEXTLENGTHW_, (WPARAM)index, 0);
        put_value(" length", length);
        put_value(" got", (DWORD)SendMessageW(bar, SB_GETTEXTW_, (WPARAM)index, (LPARAM)text));
        put(" text=");
        for (i = 0; i < 64 && text[i]; i++) {
            char one[2];
            one[0] = (char)text[i];
            one[1] = 0;
            put(one);
        }
        put("\r\n");
    }
}

static void set_text(HWND bar, int part, const unsigned short *text) {
    put_value("settext", (DWORD)SendMessageW(bar, SB_SETTEXTW_, (WPARAM)part, (LPARAM)text));
    put("\r\n");
}

/* `parent` の子の帯を作り、一つの区画の右の端と WM_SIZE の後を問う (7-Zip File Manager の帯は子のパネルの中)。 */
static void inside(const char *name, HWND parent) {
    static const int sizes[2] = {100, -1};
    HWND bar = CreateStatusWindowW(0x50000000, 0, parent, 7);
    put(name);
    put("\r\n");
    rect_of(" parent", parent, owner);
    report("inside", bar);
    put_value("setparts", (DWORD)SendMessageW(bar, SB_SETPARTS_, 2, (LPARAM)sizes));
    put("\r\n");
    put_value("size", (DWORD)SendMessageW(bar, WM_SIZE_, 0, 0));
    put("\r\n");
    report("inside sized", bar);
    DestroyWindow(bar);
}

/* 親を `width` x `height` にして、7-Zip File Manager のように帯に WM_SIZE を送る。 */
static void resize(const char *name, HWND bar, int width, int height) {
    MoveWindow(owner, 0, 0, width, height, 0);
    put_value("size", (DWORD)SendMessageW(bar, WM_SIZE_, 0, 0));
    put("\r\n");
    report(name, bar);
}

static void run(void) {
    static const DWORD controls[2] = {8, 0x4};
    static const int sizes[4] = {220, 320, 420, -1};
    static const int two[2] = {100, 200};
    static const unsigned short ABC[] = {'a', 'b', 'c', 0};
    static const unsigned short LONG_TEXT[] = {'1', '2', '3', ' ', 'o', 'b', 'j', 'e', 'c', 't', '(', 's', ')', 0};
    static const unsigned short EMPTY[] = {0};
    static struct {
        UINT style;
        WNDPROC proc;
        int extra[2];
        HINSTANCE instance;
        void *icon;
        void *cursor;
        void *background;
        const unsigned short *menu;
        const unsigned short *name;
    } window_class;
    HWND bar;

    put_value("init", (DWORD)InitCommonControlsEx(controls));
    put("\r\n");
    window_class.proc = proc;
    window_class.instance = GetModuleHandleW(0);
    window_class.name = PARENT_CLASS;
    RegisterClassW(&window_class);
    owner = CreateWindowExW(0, PARENT_CLASS, 0, 0x00CF0000u, 0, 0, 600, 400, 0, 0, window_class.instance, 0);
    logging = 1;
    bar = CreateStatusWindowW(0x50000000, 0, owner, 5);
    report("created", bar);
    put_value("class style", GetClassLongA(bar, -26));
    put_value(" font", SendMessageW(bar, WM_GETFONT_, 0, 0) != 0);
    put("\r\n");
    set_text(bar, 0, ABC);
    report("one part", bar);
    put_value("setparts", (DWORD)SendMessageW(bar, SB_SETPARTS_, 4, (LPARAM)sizes));
    put("\r\n");
    report("four parts", bar);
    set_text(bar, 0, LONG_TEXT);
    set_text(bar, 1, ABC);
    set_text(bar, 2, EMPTY);
    set_text(bar, 3, 0);
    set_text(bar, 4, ABC);
    report("texts", bar);
    resize("smaller", bar, 400, 300);
    resize("narrow", bar, 150, 100);
    resize("larger", bar, 800, 500);
    put_value("setparts", (DWORD)SendMessageW(bar, SB_SETPARTS_, 2, (LPARAM)two));
    put("\r\n");
    report("two parts", bar);
    put_value("move", (DWORD)MoveWindow(bar, 0, 0, 0, 0, 1));
    put("\r\n");
    report("moved", bar);
    DestroyWindow(bar);
    bar = CreateStatusWindowW(0x50000000, LONG_TEXT, owner, 6);
    report("with text", bar);
    DestroyWindow(bar);
    logging = 0;
    {
        /* 枠の無い子のパネル、大きさの変えられる子のパネル、大きさの変えられない重なるウィンドウ。 */
        HWND panel = CreateWindowExW(0, PARENT_CLASS, 0, 0x50000000u, 0, 0, 500, 300, owner, 0, window_class.instance, 0);
        inside("panel", panel);
        DestroyWindow(panel);
        panel = CreateWindowExW(0, PARENT_CLASS, 0, 0x50040000u, 0, 0, 500, 300, owner, 0, window_class.instance, 0);
        inside("thick panel", panel);
        DestroyWindow(panel);
        panel = CreateWindowExW(0, PARENT_CLASS, 0, 0x00C80000u, 0, 0, 500, 300, 0, 0, window_class.instance, 0);
        inside("fixed window", panel);
        DestroyWindow(panel);
    }
    DestroyWindow(owner);
}
