/*
 * ReBarWindow32 を 7-Zip File Manager の順 (作成、RB_SETBARINFO、ツールバーの子を持つ帯の RB_INSERTBANDW) で作り、親への知らせ、
 * 窓とクライアントの長方形、行、帯の情報、子の位置を問うゲスト。guest/rebar.c は版 5.82、guest/rebar6.c は版 6 の manifest を持つ。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const void *controls);
IMPORT DWORD WINAPI GetClassLongA(HWND hwnd, int index);
IMPORT ATOM WINAPI RegisterClassW(const void *class_info);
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

#define RB_SETBARINFO_ 0x404u
#define RB_GETRECT_ 0x409u
#define RB_INSERTBANDW_ 0x40Au
#define RB_GETBANDCOUNT_ 0x40Cu
#define RB_GETROWCOUNT_ 0x40Du
#define RB_GETROWHEIGHT_ 0x40Eu
#define RB_GETBARHEIGHT_ 0x41Bu
#define RB_GETBANDINFOW_ 0x41Cu
#define TB_BUTTONSTRUCTSIZE_ 0x41Eu
#define TB_ADDBUTTONSW_ 0x444u
#define TB_GETMAXSIZE_ 0x453u

typedef struct {
    UINT cbSize;
    UINT fMask;
    UINT fStyle;
    DWORD clrFore;
    DWORD clrBack;
    unsigned short *lpText;
    UINT cch;
    int iImage;
    HWND hwndChild;
    UINT cxMinChild;
    UINT cyMinChild;
    UINT cx;
    void *hbmBack;
    UINT wID;
    UINT cyChild;
    UINT cyMaxChild;
    UINT cyIntegral;
    UINT cxIdeal;
    LPARAM lParam;
    UINT cxHeader;
} BAND; /* 0x50 バイト */

typedef struct {
    int bitmap;
    int command;
    unsigned char state;
    unsigned char style;
    unsigned char reserved[2];
    DWORD data;
    int string;
} TBBUTTON_;

static const unsigned short PARENT_CLASS[] = {'S', 'a', 'k', 'e', 'R', 'e', 'b', 'a', 'r', 0};
static const unsigned short REBAR_CLASS[] = {'R', 'e', 'B', 'a', 'r', 'W', 'i', 'n', 'd', 'o', 'w', '3', '2', 0};
static const unsigned short BAR_CLASS[] = {'T', 'o', 'o', 'l', 'b', 'a', 'r', 'W', 'i', 'n', 'd', 'o', 'w', '3', '2', 0};
static HWND owner;
static int logging;
static HWND child_rebar;
static HWND command_child;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == 0x111u) {
        put("  parent command");
        put_value(" wparam", (DWORD)wparam);
        put_value(" from.child", (HWND)lparam == command_child);
        put("\r\n");
        return 0x77;
    }
    if (logging && msg == 0x4Eu && ((const DWORD *)lparam)[2] == 0x1234u) {
        put("  parent notify");
        put_value(" wparam", (DWORD)wparam);
        put_value(" from.child", ((const DWORD *)lparam)[0] == (DWORD)command_child);
        put("\r\n");
        return 0x55;
    }
    if (logging && (msg == 0x4Eu || msg == 0x55u || msg == 0x210u)) {
        put("  parent");
        put_value(" msg", msg);
        if (msg == 0x4Eu) {
            /* NMHDR の後の語。CHILDSIZE は 10 語 (帯、番号、子と帯の長方形)、AUTOBREAK は 6 語、他の知らせは無し。 */
            const DWORD *words = (const DWORD *)lparam;
            int extra = words[2] == 0xFFFFFCB9u ? 10 : words[2] == 0xFFFFFCABu ? 6 : 0;
            int index;
            put_value(" code", words[2]);
            put_value(" from", words[0] == (DWORD)child_rebar);
            for (index = 0; index < extra; index++) {
                put_value(" w", words[3 + index]);
            }
        } else {
            put_value(" wparam", msg == 0x210u ? (DWORD)wparam & 0xFFFFu : 0);
            put_value(" lparam", msg == 0x55u ? (DWORD)lparam : 0);
        }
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

static void report(const char *name, HWND rebar, HWND *children) {
    RECT rect;
    BAND band;
    int count;
    int index;
    UINT i;

    put(name);
    put("\r\n");
    rect_of(" window", rebar, owner);
    GetClientRect(rebar, &rect);
    put_value(" client.right", (DWORD)rect.right);
    put_value(" client.bottom", (DWORD)rect.bottom);
    put_value(" style", (DWORD)GetWindowLongW(rebar, -16));
    put_value(" exstyle", (DWORD)GetWindowLongW(rebar, -20));
    put("\r\n");
    count = (int)SendMessageW(rebar, RB_GETBANDCOUNT_, 0, 0);
    put_value(" count", (DWORD)count);
    put_value(" rows", (DWORD)SendMessageW(rebar, RB_GETROWCOUNT_, 0, 0));
    put_value(" height", (DWORD)SendMessageW(rebar, RB_GETBARHEIGHT_, 0, 0));
    put("\r\n");
    for (index = 0; index < count; index++) {
        rect.left = rect.top = rect.right = rect.bottom = 0;
        put_value(" band", (DWORD)SendMessageW(rebar, RB_GETRECT_, (WPARAM)index, (LPARAM)&rect));
        put_value(" left", (DWORD)rect.left);
        put_value(" top", (DWORD)rect.top);
        put_value(" right", (DWORD)rect.right);
        put_value(" bottom", (DWORD)rect.bottom);
        put_value(" rowheight", (DWORD)SendMessageW(rebar, RB_GETROWHEIGHT_, (WPARAM)index, 0));
        put("\r\n");
        for (i = 0; i < sizeof band / 4; i++) {
            ((volatile UINT *)&band)[i] = 0;
        }
        band.cbSize = sizeof band;
        band.fMask = 0x871u; /* STYLE | CHILD | CHILDSIZE | SIZE | HEADERSIZE */
        put_value("  info", (DWORD)SendMessageW(rebar, RB_GETBANDINFOW_, (WPARAM)index, (LPARAM)&band));
        put_value(" style", band.fStyle);
        put_value(" cxmin", band.cxMinChild);
        put_value(" cymin", band.cyMinChild);
        put_value(" cx", band.cx);
        put_value(" cxheader", band.cxHeader);
        put("\r\n");
        rect_of("  child", children[index], rebar);
        put_value("  child.parent", GetParent(children[index]) == rebar);
        put("\r\n");
    }
}

/* 7-Zip File Manager の帯のツールバー: `count` 個のボタン。 */
static HWND toolbar(HWND rebar, int count) {
    TBBUTTON_ button = {0};
    HWND bar = CreateWindowExW(0, BAR_CLASS, 0, 0x50000944u, 0, 0, 0, 0, rebar, 0, GetModuleHandleW(0), 0);
    int index;
    SendMessageW(bar, TB_BUTTONSTRUCTSIZE_, sizeof button, 0);
    button.state = 4;
    for (index = 0; index < count; index++) {
        button.command = 100 + index;
        SendMessageW(bar, TB_ADDBUTTONSW_, 1, (LPARAM)&button);
    }
    return bar;
}

static void insert(HWND rebar, HWND child) {
    BAND band;
    RECT size;
    UINT i;
    for (i = 0; i < sizeof band / 4; i++) {
        ((volatile UINT *)&band)[i] = 0;
    }
    SendMessageW(child, TB_GETMAXSIZE_, 0, (LPARAM)&size);
    band.cbSize = sizeof band;
    band.fMask = 0x71u; /* STYLE | CHILD | CHILDSIZE | SIZE */
    band.fStyle = 0x100u; /* RBBS_NOGRIPPER */
    band.hwndChild = child;
    band.cxMinChild = (UINT)size.left;
    band.cyMinChild = (UINT)size.top;
    band.cx = (UINT)size.left;
    put_value("insert", (DWORD)SendMessageW(rebar, RB_INSERTBANDW_, (WPARAM)-1, (LPARAM)&band));
    put("\r\n");
}

/* 7-Zip File Manager が親の大きさに合わせて帯を動かすときのように、幅を替える。 */
static void resize(const char *name, HWND rebar, int width, HWND *children) {
    put_value("move", (DWORD)MoveWindow(rebar, 0, 0, width, (int)SendMessageW(rebar, RB_GETBARHEIGHT_, 0, 0), 1));
    put("\r\n");
    report(name, rebar, children);
}

static void scenario(const char *name, int first, int second) {
    static const DWORD info[3] = {12, 0, 0};
    HWND rebar;
    HWND children[2];

    put("== ");
    put(name);
    put("\r\n");
    logging = 1;
    rebar = CreateWindowExW(0x80u, REBAR_CLASS, 0, 0x56800649u, 0, 0, 0, 0, owner, 0, GetModuleHandleW(0), 0);
    child_rebar = rebar;
    report("created", rebar, children);
    put_value("class style", GetClassLongA(rebar, -26));
    put("\r\n");
    put_value("barinfo", (DWORD)SendMessageW(rebar, RB_SETBARINFO_, 0, (LPARAM)info));
    put("\r\n");
    children[0] = toolbar(rebar, first);
    insert(rebar, children[0]);
    report("one", rebar, children);
    if (second) {
        children[1] = toolbar(rebar, second);
        insert(rebar, children[1]);
        report("two", rebar, children);
        resize("wide", rebar, 584, children);
        resize("narrow", rebar, 130, children);
        resize("wide again", rebar, 584, children);
    }
    logging = 0;
    DestroyWindow(rebar);
}

static void flatten(const char *name, HWND rebar, int width, HWND *children) {
    put_value("move", (DWORD)MoveWindow(rebar, 0, 0, width, 0, 1));
    put("\r\n");
    report(name, rebar, children);
}

/* 幅を決めてから三つの帯を足し、幅を替える。 */
static void three(void) {
    static const DWORD info[3] = {12, 0, 0};
    HWND rebar;
    HWND children[3];
    int index;

    put("== three\r\n");
    logging = 1;
    rebar = CreateWindowExW(0x80u, REBAR_CLASS, 0, 0x56800649u, 0, 0, 0, 0, owner, 0, GetModuleHandleW(0), 0);
    child_rebar = rebar;
    put_value("barinfo", (DWORD)SendMessageW(rebar, RB_SETBARINFO_, 0, (LPARAM)info));
    put("\r\n");
    resize("empty", rebar, 584, children);
    for (index = 0; index < 3; index++) {
        children[index] = toolbar(rebar, 3 + index);
        insert(rebar, children[index]);
        report("added", rebar, children);
    }
    resize("two fit", rebar, 220, children);
    resize("one fits", rebar, 130, children);
    resize("wide again", rebar, 584, children);
    resize("between", rebar, 300, children);
    /* 幅を替えずに高さだけを替える (7-Zip File Manager は高さ 0 で動かす)。 */
    flatten("flat", rebar, 300, children);
    flatten("flat again", rebar, 300, children);
    logging = 0;
    DestroyWindow(rebar);
}

IMPORT LONG WINAPI SetWindowLongW(HWND hwnd, int index, LONG value);
IMPORT LRESULT WINAPI CallWindowProcW(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
static WNDPROC old_child;

static LRESULT CALLBACK spy_child(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        put("  child");
        put_value(" msg", msg);
        put("\r\n");
    }
    return CallWindowProcW(old_child, hwnd, msg, wparam, lparam);
}

/* 親が帯でないツールバーを帯に入れる (7-Zip File Manager)。 */
static void foreign(void) {
    static const DWORD info[3] = {12, 0, 0};
    HWND rebar;
    HWND children[1];

    put("== foreign\r\n");
    rebar = CreateWindowExW(0x80u, REBAR_CLASS, 0, 0x56800649u, 0, 0, 0, 0, owner, 0, GetModuleHandleW(0), 0);
    child_rebar = rebar;
    put_value("barinfo", (DWORD)SendMessageW(rebar, RB_SETBARINFO_, 0, (LPARAM)info));
    put("\r\n");
    children[0] = toolbar(owner, 3);
    old_child = (WNDPROC)SetWindowLongW(children[0], -4, (LONG)spy_child);
    logging = 1;
    insert(rebar, children[0]);
    put_value("child.parent.rebar", GetParent(children[0]) == rebar);
    put_value(" child.parent.owner", GetParent(children[0]) == owner);
    put("\r\n");
    /* 子の知らせは帯が親へ回す (7-Zip File Manager のパスの欄の CBN_EDITCHANGE)。 */
    command_child = children[0];
    put_value("command", (DWORD)SendMessageW(rebar, 0x111u, 0x000503EBu, (LPARAM)children[0]));
    put("\r\n");
    {
        DWORD header[3];
        header[0] = (DWORD)children[0];
        header[1] = 9;
        header[2] = 0x1234u;
        put_value("notify", (DWORD)SendMessageW(rebar, 0x4Eu, 9, (LPARAM)header));
        put("\r\n");
    }
    logging = 0;
    report("foreign", rebar, children);
    DestroyWindow(rebar);
}

static void run(void) {
    static const DWORD controls[2] = {8, 0x404};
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

    put_value("init", (DWORD)InitCommonControlsEx(controls));
    put("\r\n");
    window_class.proc = proc;
    window_class.instance = GetModuleHandleW(0);
    window_class.name = PARENT_CLASS;
    RegisterClassW(&window_class);
    owner = CreateWindowExW(0, PARENT_CLASS, 0, 0x00CF0000u, 0, 0, 600, 400, 0, 0, window_class.instance, 0);
    scenario("one row", 3, 4);
    scenario("narrowed", 18, 14);
    three();
    foreign();
    DestroyWindow(owner);
}
