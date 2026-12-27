/*
 * 列のある一覧 (comctl32 の SysListView32、LVS_REPORT) の、ドラッグの始まりを問うゲスト。
 *
 * 隠れた一覧にマウスの移動・キー・他のボタン・ボタンを離すメッセージを先に積んでから、押すメッセージを送る。親が受ける知らせと、後の選び、列に残った
 * メッセージを書く。絵は描かない。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);

#define WM_NOTIFY 0x004Eu
#define WM_NOTIFYFORMAT 0x0055u
#define WM_PARENTNOTIFY 0x0210u
#define WM_COMMAND 0x0111u
#define WS_CHILD 0x40000000u
#define LVS_REPORT 0x0001u
#define LVS_SINGLESEL 0x0004u
#define ICC_LISTVIEW_CLASSES 0x0001u

#define LVM_FIRST 0x1000u
#define LVM_GETITEMCOUNT (LVM_FIRST + 4u)
#define LVM_GETITEMA (LVM_FIRST + 5u)
#define LVM_SETITEMA (LVM_FIRST + 6u)
#define LVM_INSERTITEMA (LVM_FIRST + 7u)
#define LVM_DELETEITEM (LVM_FIRST + 8u)
#define LVM_DELETEALLITEMS (LVM_FIRST + 9u)
#define LVM_GETNEXTITEM (LVM_FIRST + 12u)
#define LVM_INSERTCOLUMNA (LVM_FIRST + 27u)
#define LVM_GETCOLUMNWIDTH (LVM_FIRST + 29u)
#define LVM_SETITEMSTATE (LVM_FIRST + 43u)
#define LVM_GETITEMSTATE (LVM_FIRST + 44u)
#define LVM_GETITEMTEXTA (LVM_FIRST + 45u)
#define LVM_SETITEMTEXTA (LVM_FIRST + 46u)
#define LVM_GETSELECTEDCOUNT (LVM_FIRST + 50u)

#define LVCF_FMT 0x0001u
#define LVCF_WIDTH 0x0002u
#define LVCF_TEXT 0x0004u
#define LVIF_TEXT 0x0001u
#define LVIF_PARAM 0x0004u
#define LVIF_STATE 0x0008u
#define LVIS_FOCUSED 0x0001u
#define LVIS_SELECTED 0x0002u
#define LVNI_SELECTED 0x0002u
#define LVNI_FOCUSED 0x0001u

typedef struct {
    UINT mask;
    int fmt;
    int cx;
    const char *text;
    int text_max;
    int subitem;
} Column;

typedef struct {
    UINT mask;
    int item;
    int subitem;
    UINT state;
    UINT state_mask;
    char *text;
    int text_max;
    int image;
    LPARAM param;
} Item;

typedef struct {
    HWND from;
    UINT id;
    UINT code;
} Notify;

typedef struct {
    Notify header;
    int item;
    int subitem;
    UINT new_state;
    UINT old_state;
    UINT changed;
    POINT action;
    LPARAM param;
} ListNotify;

typedef struct {
    Notify header;
    Item item;
} DispInfo;

static HWND list;
static BOOL logging;
/* 親が LVN_ITEMCHANGING と LVN_DELETEALLITEMS に返す答え。 */
static LRESULT veto;
static LRESULT rclick_answer;
static LRESULT suppress;
/* この番号の項目の LVN_ITEMCHANGING だけを拒む (-1 はどれも拒まない)。 */
static int veto_only = -1;
/* 親が LVN_KEYDOWN に返す答え。 */
static LRESULT keyed;

IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        if (msg == WM_NOTIFY) {
            const ListNotify *notify = (const ListNotify *)lparam;
            DWORD code = notify->header.code;
            put("  notify");
            field("code", code);
            field("own", (DWORD)(list == NULL || notify->header.from == list));
            /* LVN_ITEMCHANGING・ITEMCHANGED・INSERTITEM・DELETEITEM・DELETEALLITEMS は NMLISTVIEW。 */
            if (code >= 0xFFFFFF9Bu - 9u && code <= 0xFFFFFF9Cu && code != 0xFFFFFF93u) {
                field("item", (DWORD)notify->item);
                field("subitem", (DWORD)notify->subitem);
                field("new", notify->new_state);
                field("old", notify->old_state);
                field("changed", notify->changed);
                field("param", (DWORD)notify->param);
            }
            /* LVN_KEYDOWN は詰めた NMLVKEYDOWN (仮想キーは 2 バイト)。 */
            if (code == 0xFFFFFF65u) {
                const unsigned short *keys = (const unsigned short *)((const Notify *)lparam + 1);
                field("vk", keys[0]);
                field("flags", (DWORD)keys[1] | ((DWORD)keys[2] << 16));
            }
            /* LVN_ITEMACTIVATE は NMITEMACTIVATE (NMLISTVIEW の後に uKeyFlags)。 */
            if (code == 0xFFFFFF8Eu) {
                const DWORD *words = (const DWORD *)((const Notify *)lparam + 1);
                int at;
                /* uNewState・uOldState・lParam は定まらない値なので書かない。 */
                for (at = 0; at < 9; at++) {
                    if (at != 2 && at != 3 && at != 7) {
                        field("word", words[at]);
                    }
                }
            }
            if (code == 0xFFFFFF6Au) {
                DispInfo *info = (DispInfo *)lparam;
                field("mask", info->item.mask);
                field("item", (DWORD)info->item.item);
                field("subitem", (DWORD)info->item.subitem);
                field("max", (DWORD)info->item.text_max);
                field("param", (DWORD)info->item.param);
                if ((info->item.mask & LVIF_TEXT) != 0 && info->item.param == 77) {
                    static char asked[] = "asked";
                    info->item.text = asked;
                }
            }
            /* NM_CLICK (-2)・NM_DBLCLK (-3)・NM_RCLICK (-5)・NM_RDBLCLK (-6) と LVN_BEGINDRAG (-109)・LVN_BEGINRDRAG (-111)。 */
            if (code == 0xFFFFFFFEu || code == 0xFFFFFFFDu || code == 0xFFFFFFFBu || code == 0xFFFFFFFAu || code == 0xFFFFFF93u || code == 0xFFFFFF91u) {
                const DWORD *words = (const DWORD *)((const Notify *)lparam + 1);
                field("item", words[0]);
                field("subitem", words[1]);
                field("x", words[5]);
                field("y", words[6]);
                if (code != 0xFFFFFF93u && code != 0xFFFFFF91u) {
                    field("flags", words[8]);
                }
            }
            put("\r\n");
            if (code == 0xFFFFFFFBu) {
                return rclick_answer;
            }
            if (code == 0xFFFFFF65u) {
                return keyed;
            }
            if (code == 0xFFFFFF9Cu) {
                return veto || ((const ListNotify *)lparam)->item == veto_only;
            }
            if (code == 0xFFFFFF98u) {
                return suppress;
            }
            return 0;
        } else if (msg == WM_NOTIFYFORMAT || msg == WM_PARENTNOTIFY || msg == WM_COMMAND || msg == 0x0129u || msg == 0x007Bu) {
            put("  msg");
            field("msg", msg);
            /* WM_CONTEXTMENU の wParam はハンドルなので、一覧かどうかを書く。 */
            field("wparam", msg == WM_NOTIFYFORMAT ? 0u : msg == 0x007Bu ? (DWORD)((HWND)wparam == list) : wparam);
            field("lparam", msg == WM_NOTIFYFORMAT ? (DWORD)lparam : 0u);
            put("\r\n");
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

IMPORT BOOL WINAPI SetKeyboardState(unsigned char *keys);
IMPORT BOOL WINAPI GetKeyboardState(unsigned char *keys);

static void column(const char *text, int width) {
    Column column = {LVCF_FMT | LVCF_WIDTH | LVCF_TEXT, 0, 0, NULL, 0, 0};
    column.cx = width;
    column.text = text;
    SendMessageA(list, LVM_INSERTCOLUMNA, 0, (LPARAM)&column);
}

static void insert(int index, char *text) {
    Item item = {LVIF_TEXT | LVIF_PARAM, 0, 0, 0, 0, NULL, 0, 0, 0};
    item.item = index;
    item.text = text;
    item.param = index + 1;
    SendMessageA(list, LVM_INSERTITEMA, 0, (LPARAM)&item);
}

static void states(void) {
    int count = (int)SendMessageA(list, LVM_GETITEMCOUNT, 0, 0);
    int row;
    put("  states");
    for (row = 0; row < count; row++) {
        put(" ");
        put_hex((DWORD)SendMessageA(list, LVM_GETITEMSTATE, (WPARAM)row, 0xFF));
    }
    /* LVM_GETSELECTIONMARK。 */
    field("mark", (DWORD)SendMessageA(list, 0x1042u, 0, 0));
    put("\r\n");
}

static void hold(int shift, int control) {
    static unsigned char keys[256];
    GetKeyboardState(keys);
    keys[0x10] = shift ? 0x80 : 0;
    keys[0x11] = control ? 0x80 : 0;
    SetKeyboardState(keys);
}

typedef struct {
    int left;
    int top;
    int right;
    int bottom;
} Box;

IMPORT BOOL WINAPI GetClientRect(HWND hwnd, Box *box);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, Box *box);


static LONG inner;

static LRESULT CALLBACK watched(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && (msg == 0x0007u || msg == 0x0008u || msg == 0x007Bu || msg == 0x0202u || msg == 0x0205u || msg == 0x0215u)) {
        put("  list");
        field("msg", msg);
        field("lparam", msg == 0x007Bu || msg == 0x0202u || msg == 0x0205u ? (DWORD)lparam : 0u);
        put("\r\n");
    }
    return CallWindowProcA((void *)(size_t)inner, hwnd, msg, wparam, lparam);
}

static void open(HWND parent, DWORD style, int height, int count) {
    int at;
    static char name[] = "row00";
    logging = FALSE;
    hold(0, 0);
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | style, 0, 0, 200, height, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    inner = SetWindowLongA(list, -4, (LONG)(size_t)watched);
    column("Size", 50);
    column("Name", 120);
    for (at = 0; at < count; at++) {
        name[3] = (char)('0' + at / 10);
        name[4] = (char)('0' + at % 10);
        insert(at, name);
    }
    logging = TRUE;
}

/* LVM_GETTOPINDEX と LVM_GETCOUNTPERPAGE。 */
static void view(void) {
    put("  view");
    field("top", (DWORD)SendMessageA(list, 0x1027u, 0, 0));
    field("page", (DWORD)SendMessageA(list, 0x1028u, 0, 0));
    put("\r\n");
}


/* 行 row (先頭から数えて) の中ほどの y。 */
static int row_y(int row) {
    Box value = {0, 0, 0, 0};
    SendMessageA(list, 0x100Eu, (WPARAM)row, (LPARAM)&value);
    return (value.top + value.bottom) / 2;
}

/* フォーカスを親に返してから壊す。 */
static void shut(HWND parent) {
    SetFocus(parent);
    DestroyWindow(list);
}

IMPORT BOOL WINAPI ClientToScreen(HWND hwnd, POINT *point);

static LPARAM at(int x, int y) {
    return (LPARAM)(((DWORD)y << 16) | ((DWORD)x & 0xFFFFu));
}

/* クライアントの (x, y) を画面の座標にする。 */
static POINT screen(int x, int y) {
    POINT point;
    point.x = x;
    point.y = y;
    ClientToScreen(list, &point);
    return point;
}

/*
 * 積んだマウスのメッセージの pt は lParam の値がそのまま入る (カーソルの位置は使われない)。pt がクライアントの (x, y) の
 * 画面の位置になるように、lParam に画面の座標を入れて積み、狙いとの差を書く。
 */
static void queue(UINT message, WPARAM wparam, int x, int y) {
    POINT point = screen(x, y);
    MSG msg;
    PostMessageA(list, message, wparam, at(point.x, point.y));
    if (PeekMessageA(&msg, list, message, message, 0)) {
        line("  pt.dx", (DWORD)(msg.pt.x - point.x));
        line("  pt.dy", (DWORD)(msg.pt.y - point.y));
    }
}

/* 列に残った入力のメッセージを取り出して書く。 */
static void drain(void) {
    MSG msg;
    while (PeekMessageA(&msg, list, 0x0100u, 0x0209u, PM_REMOVE)) {
        line("  left", msg.message);
    }
    logging = FALSE;
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    logging = TRUE;
}

static void press(const char *name, UINT down, int x, int y) {
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(list, down, down == 0x0204u ? 2u : 1u, at(x, y)));
    states();
    view();
    line("  focus", (DWORD)(GetFocus() == list));
    drain();
}

/* 押した所から (dx, dy) だけ動かして離す。 */
static void drag(const char *name, HWND parent, DWORD style, UINT down, int x, int row, int dx, int dy) {
    int y;
    put("== ");
    put(name);
    put("\r\n");
    SetFocus(parent);
    open(parent, style, 150, 5);
    logging = FALSE;
    y = row >= 0 ? row_y(row) : 140;
    logging = TRUE;
    queue(0x0200u, down == 0x0204u ? 2u : 1u, x + dx, y + dy);
    queue(down + 1u, 0, x + dx, y + dy);
    press(name, down, x, y);
    shut(parent);
}

/* 押して離れる前に message を一つ挟む。 */
static void between(const char *name, HWND parent, UINT down, UINT message, WPARAM wparam, LPARAM lparam) {
    int y;
    put("== ");
    put(name);
    put("\r\n");
    SetFocus(parent);
    open(parent, LVS_REPORT, 150, 5);
    logging = FALSE;
    y = row_y(1);
    logging = TRUE;
    PostMessageA(list, message, wparam, lparam == 0 ? at(8, y) : lparam);
    queue(down + 1u, 0, 8, y);
    press(name, down, 8, y);
    shut(parent);
}

/* 前もって選んでから、Shift・Ctrl を押して、ドラッグする。 */
static void chosen(const char *name, HWND parent, int focused, UINT down, WPARAM held, int row) {
    int y0, y3, y;
    put("== ");
    put(name);
    put("\r\n");
    SetFocus(parent);
    open(parent, LVS_REPORT, 150, 5);
    logging = FALSE;
    y0 = row_y(0);
    y3 = row_y(3);
    y = row_y(row);
    /* 0 行から 3 行を選ぶ。 */
    PostMessageA(list, 0x0202u, 0, at(8, y0));
    SendMessageA(list, 0x0201u, 1, at(8, y0));
    hold(1, 0);
    PostMessageA(list, 0x0202u, 4, at(8, y3));
    SendMessageA(list, 0x0201u, 5, at(8, y3));
    if (!focused) {
        SetFocus(parent);
    }
    hold((held & 4u) != 0, (held & 8u) != 0);
    logging = TRUE;
    queue(0x0200u, held | (down == 0x0204u ? 2u : 1u), 28, y);
    queue(down == 0x0204u ? 0x0205u : 0x0202u, held, 28, y);
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(list, down, held | (down == 0x0204u || down == 0x0206u ? 2u : 1u), at(8, y)));
    hold(0, 0);
    states();
    view();
    line("  focus", (DWORD)(GetFocus() == list));
    drain();
    shut(parent);
}

/* 親が LVN_ITEMCHANGING を拒む一覧でドラッグする。 */
static void vetoed(const char *name, HWND parent) {
    veto = 1;
    drag(name, parent, LVS_REPORT, 0x0201u, 8, 1, 20, 0);
    veto = 0;
}

IMPORT BOOL WINAPI SetCursorPos(int x, int y);
IMPORT BOOL WINAPI GetCursorPos(POINT *point);
IMPORT BOOL WINAPI PostThreadMessageA(DWORD thread, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

/* 積んだメッセージの pt が lParam の点 (1) か、カーソル (2) か、他かを書く。 */
static void source(const char *name, HWND hwnd, UINT message, int x, int y, int to_thread) {
    POINT cursor;
    MSG msg;
    DWORD kind;
    SetCursorPos(100, 100);
    GetCursorPos(&cursor);
    if (to_thread) {
        PostThreadMessageA(GetCurrentThreadId(), message, 0, at(x, y));
    } else {
        PostMessageA(hwnd, message, 0, at(x, y));
    }
    put(name);
    field("msg", message);
    if (PeekMessageA(&msg, hwnd, message, message, PM_REMOVE)) {
        kind = msg.pt.x == x && msg.pt.y == y ? 1u : msg.pt.x == cursor.x && msg.pt.y == cursor.y ? 2u : 0u;
        field("kind", kind);
    }
    put("\r\n");
}

static void sources(HWND parent) {
    static const UINT messages[] = {0x0084u, 0x00A0u, 0x00A1u, 0x0100u, 0x0102u, 0x0200u, 0x0201u, 0x0202u, 0x0203u, 0x0204u, 0x0205u,
                                    0x0207u, 0x0208u, 0x0209u, 0x020Au, 0x020Bu, 0x020Eu, 0x0400u};
    unsigned i;
    put("== sources\r\n");
    open(parent, LVS_REPORT, 150, 1);
    logging = FALSE;
    for (i = 0; i < sizeof(messages) / sizeof(messages[0]); i++) {
        source("  window", list, messages[i], 1234, 567, 0);
    }
    source("  negative", list, 0x0200u, -5, -7, 0);
    source("  thread", NULL, 0x0200u, 1234, 567, 1);
    source("  null", NULL, 0x0200u, 1234, 567, 0);
    shut(parent);
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listdrag: start\r\n");
    line("init", (DWORD)InitCommonControlsEx(init));
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDragParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeDragParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    {
        static const int steps[] = {3, 4, 5};
        int i;
        for (i = 0; i < 3; i++) {
            drag("right.of", parent, LVS_REPORT, 0x0201u, 8, 1, steps[i], 0);
            drag("left.of", parent, LVS_REPORT, 0x0201u, 8, 1, -steps[i], 0);
            drag("down.of", parent, LVS_REPORT, 0x0201u, 8, 1, 0, steps[i]);
            drag("up.of", parent, LVS_REPORT, 0x0201u, 8, 1, 0, -steps[i]);
        }
    }
    drag("right.button", parent, LVS_REPORT, 0x0204u, 8, 1, 20, 0);
    drag("single", parent, LVS_REPORT | LVS_SINGLESEL, 0x0201u, 8, 1, 20, 0);
    drag("second.column", parent, LVS_REPORT, 0x0201u, 80, 1, 20, 0);
    drag("below", parent, LVS_REPORT, 0x0201u, 8, -1, 20, 0);
    drag("below.near", parent, LVS_REPORT, 0x0201u, 8, -1, 2, 2);
    drag("below.up", parent, LVS_REPORT, 0x0201u, 8, -1, 0, -90);
    drag("diagonal.near", parent, LVS_REPORT, 0x0201u, 8, 1, 4, 4);
    drag("diagonal.far", parent, LVS_REPORT, 0x0201u, 8, 1, 5, 5);
    drag("below.right.button", parent, LVS_REPORT, 0x0204u, 8, -1, 20, 0);
    drag("below.single", parent, LVS_REPORT | LVS_SINGLESEL, 0x0201u, 8, -1, 20, 0);
    between("escape", parent, 0x0201u, 0x0100u, 0x1Bu, 1);
    between("other.key", parent, 0x0201u, 0x0100u, 0x41u, 1);
    between("right.during.left", parent, 0x0201u, 0x0204u, 2u, 0);
    between("left.during.right", parent, 0x0204u, 0x0201u, 1u, 0);
    between("cancel.mode", parent, 0x0201u, 0x001Fu, 0, 1);
    chosen("chosen.focused", parent, 1, 0x0201u, 0, 1);
    chosen("chosen.unfocused", parent, 0, 0x0201u, 0, 1);
    chosen("chosen.right", parent, 1, 0x0204u, 0, 1);
    chosen("chosen.ctrl", parent, 1, 0x0201u, 8, 1);
    chosen("chosen.shift", parent, 1, 0x0201u, 4, 1);
    chosen("chosen.double", parent, 1, 0x0203u, 0, 1);
    chosen("other.plain", parent, 1, 0x0201u, 0, 4);
    chosen("other.ctrl", parent, 1, 0x0201u, 8, 4);
    chosen("other.shift", parent, 1, 0x0201u, 4, 4);
    chosen("other.right", parent, 1, 0x0204u, 0, 4);
    vetoed("vetoed", parent);
    sources(parent);
    put("listdrag: end\r\n");
    ExitProcess(42);
}
