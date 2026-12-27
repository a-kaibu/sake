/*
 * 列のある一覧 (comctl32 の SysListView32、LVS_REPORT) が、マウスのボタンで何をするかを問うゲスト。
 *
 * 隠れた一覧に列と項目を足し、マウスのメッセージを送って、親が受ける知らせ、一覧自身が受けるメッセージ、後の選びと先頭の行、
 * フォーカスを書く。ボタンを離すメッセージは押す前に積んでおく (一覧が離すまで待つ)。絵は描かない。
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
            if (code >= 0xFFFFFF9Bu - 9u && code <= 0xFFFFFF9Cu) {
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


static void mouse(const char *name, UINT down, UINT up, int x, int y, WPARAM held) {
    LPARAM point = (LPARAM)(((DWORD)y << 16) | ((DWORD)x & 0xFFFFu));
    put(name);
    put(":\r\n");
    hold((held & 4u) != 0, (held & 8u) != 0);
    if (up != 0) {
        PostMessageA(list, up, held, point);
    }
    line("  answer", (DWORD)SendMessageA(list, down, held | (down == 0x0204u || down == 0x0206u ? 2u : 1u), point));
    hold(0, 0);
    states();
    view();
    line("  focus", (DWORD)(GetFocus() == list));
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

static void clicks(const char *name, HWND parent, DWORD style) {
    int y0, y1, y2, y4;
    put("== ");
    put(name);
    put("\r\n");
    open(parent, style, 150, 5);
    logging = FALSE;
    y0 = row_y(0);
    y1 = row_y(1);
    y2 = row_y(2);
    y4 = row_y(4);
    logging = TRUE;
    mouse("click.label", 0x0201u, 0x0202u, 8, y1, 0);
    mouse("click.same", 0x0201u, 0x0202u, 8, y1, 0);
    mouse("click.other", 0x0201u, 0x0202u, 8, y2, 0);
    mouse("click.second.column", 0x0201u, 0x0202u, 80, y0, 0);
    mouse("click.past.columns", 0x0201u, 0x0202u, 190, y4, 0);
    mouse("click.below", 0x0201u, 0x0202u, 8, 140, 0);
    mouse("click.again", 0x0201u, 0x0202u, 8, y1, 0);
    mouse("ctrl.click", 0x0201u, 0x0202u, 8, y2, 8);
    mouse("ctrl.click.same", 0x0201u, 0x0202u, 8, y2, 8);
    mouse("shift.click", 0x0201u, 0x0202u, 8, y4, 4);
    mouse("ctrl.shift.click", 0x0201u, 0x0202u, 8, y0, 12);
    mouse("ctrl.click.below", 0x0201u, 0x0202u, 8, 140, 8);
    mouse("double", 0x0203u, 0x0202u, 8, y2, 0);
    mouse("double.below", 0x0203u, 0x0202u, 8, 140, 0);
    mouse("right", 0x0204u, 0x0205u, 8, y1, 0);
    mouse("right.selected", 0x0204u, 0x0205u, 8, y1, 0);
    mouse("right.below", 0x0204u, 0x0205u, 8, 140, 0);
    mouse("right.double", 0x0206u, 0x0205u, 8, y2, 0);
    veto = 1;
    mouse("veto.click", 0x0201u, 0x0202u, 8, y4, 0);
    veto = 0;
    shut(parent);
}

/* 範囲で選んだ一覧の、選んでいる項目を押す。 */
static void chosen(const char *name, HWND parent) {
    int y0, y1, y3;
    put("== ");
    put(name);
    put("\r\n");
    open(parent, LVS_REPORT, 150, 5);
    logging = FALSE;
    y0 = row_y(0);
    y1 = row_y(1);
    y3 = row_y(3);
    logging = TRUE;
    mouse("click.first", 0x0201u, 0x0202u, 8, y0, 0);
    mouse("shift.click", 0x0201u, 0x0202u, 8, y3, 4);
    mouse("click.chosen", 0x0201u, 0x0202u, 8, y1, 0);
    mouse("shift.click.again", 0x0201u, 0x0202u, 8, y3, 4);
    mouse("click.chosen.focused", 0x0201u, 0x0202u, 8, y3, 0);
    mouse("shift.click.third", 0x0201u, 0x0202u, 8, y0, 4);
    mouse("right.chosen", 0x0204u, 0x0205u, 8, y1, 0);
    mouse("ctrl.click.chosen", 0x0201u, 0x0202u, 8, y3, 8);
    shut(parent);
}

/* フォーカスの無い新しい一覧を、初めに押す。 */
static void fresh(const char *name, HWND parent, UINT down, UINT up, int x, int y, WPARAM held) {
    put("== ");
    put(name);
    put("\r\n");
    SetFocus(parent);
    open(parent, LVS_REPORT, 150, 5);
    mouse(name, down, up, x, y, held);
    shut(parent);
}

/* 親が NM_RCLICK に 1 を返す。 */
static void refused(const char *name, HWND parent) {
    put("== ");
    put(name);
    put("\r\n");
    open(parent, LVS_REPORT, 150, 5);
    logging = FALSE;
    logging = TRUE;
    rclick_answer = 1;
    mouse("right", 0x0204u, 0x0205u, 8, 8, 0);
    rclick_answer = 0;
    shut(parent);
}

/* 列に残ったボタンのメッセージを取り出して書く。 */
static void drain(void) {
    MSG msg;
    while (PeekMessageA(&msg, list, 0x0201u, 0x0209u, PM_REMOVE)) {
        line("  left", msg.message);
    }
}

/* 選んでいないがフォーカスのある項目を押す。続けて、押したボタンと違うボタンが先に離れる押し方をする。 */
static void others(const char *name, HWND parent) {
    int y1;
    put("== ");
    put(name);
    put("\r\n");
    open(parent, LVS_REPORT, 150, 5);
    logging = FALSE;
    y1 = row_y(1);
    logging = TRUE;
    mouse("click.first", 0x0201u, 0x0202u, 8, y1, 0);
    mouse("click.below", 0x0201u, 0x0202u, 8, 140, 0);
    mouse("click.focused", 0x0201u, 0x0202u, 8, y1, 0);
    drain();
    PostMessageA(list, 0x0205u, 0, 0);
    mouse("left.ends.right", 0x0201u, 0x0202u, 8, y1, 0);
    drain();
    shut(parent);
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listclick: start\r\n");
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
    wc.class_name = "SakeClickParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeClickParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    clicks("multi", parent, LVS_REPORT);
    clicks("single", parent, LVS_REPORT | LVS_SINGLESEL);
    chosen("chosen", parent);
    fresh("fresh.below", parent, 0x0201u, 0x0202u, 8, 140, 0);
    fresh("fresh.right", parent, 0x0204u, 0x0205u, 8, 24, 0);
    fresh("fresh.double", parent, 0x0203u, 0x0202u, 8, 24, 0);
    refused("rclick.refused", parent);
    others("others", parent);
    put("listclick: end\r\n");
    ExitProcess(42);
}
