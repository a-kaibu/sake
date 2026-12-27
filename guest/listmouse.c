/*
 * 列のある一覧 (comctl32 の SysListView32、LVS_REPORT) の行の位置と、マウスとページ送りが何をするかを問うゲスト。
 *
 * 隠れた一覧に列と項目を足し、行と見出しの矩形を書いてから、マウスとキーのメッセージを送って、親が受ける知らせと、後の選びと
 * 先頭の行を書く。ボタンを離すメッセージは押す前に積んでおく (一覧が離すまで待つ)。絵は描かない。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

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
        } else if (msg == WM_NOTIFYFORMAT || msg == WM_PARENTNOTIFY || msg == WM_COMMAND || msg == 0x0129u) {
            put("  msg");
            field("msg", msg);
            field("wparam", msg == WM_NOTIFYFORMAT ? 0u : wparam);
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

static void send(const char *name, UINT message, WPARAM wparam) {
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(list, message, wparam, 1));
    states();
}

static void put_state(const char *name, int index) {
    Item item = {0, 0, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED, NULL, 0, 0, 0};
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(list, LVM_SETITEMSTATE, (WPARAM)index, (LPARAM)&item));
    states();
}

typedef struct {
    int left;
    int top;
    int right;
    int bottom;
} Box;

IMPORT BOOL WINAPI GetClientRect(HWND hwnd, Box *box);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, Box *box);

static void box(const char *name, const Box *value) {
    put(name);
    field("left", (DWORD)value->left);
    field("top", (DWORD)value->top);
    field("right", (DWORD)value->right);
    field("bottom", (DWORD)value->bottom);
    put("\r\n");
}

static void open(HWND parent, DWORD style, int height, int count) {
    int at;
    static char name[] = "row00";
    logging = FALSE;
    hold(0, 0);
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | style, 0, 0, 200, height, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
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

static void geometry(int item) {
    static const char *const parts[] = {"  bounds", "  icon", "  label", "  select"};
    int part;
    for (part = 0; part < 4; part++) {
        Box value = {0, 0, 0, 0};
        value.left = part;
        /* LVM_GETITEMRECT。 */
        line("  answer", (DWORD)SendMessageA(list, 0x100Eu, (WPARAM)item, (LPARAM)&value));
        box(parts[part], &value);
    }
}

static void shape(const char *name, HWND parent, DWORD style, int height, int count) {
    Box value;
    HWND header;
    put("== ");
    put(name);
    put("\r\n");
    open(parent, style, height, count);
    GetClientRect(list, &value);
    box("client", &value);
    /* LVM_GETHEADER。 */
    header = (HWND)SendMessageA(list, 0x101Fu, 0, 0);
    GetWindowRect(header, &value);
    {
        Box whole;
        GetWindowRect(list, &whole);
        value.left -= whole.left;
        value.right -= whole.left;
        value.top -= whole.top;
        value.bottom -= whole.top;
    }
    box("header", &value);
    view();
    geometry(0);
    geometry(2);
    DestroyWindow(list);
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
}

/* 行 row (先頭から数えて) の中ほどの y。 */
static int row_y(int row) {
    Box value = {0, 0, 0, 0};
    SendMessageA(list, 0x100Eu, (WPARAM)row, (LPARAM)&value);
    return (value.top + value.bottom) / 2;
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
    DestroyWindow(list);
}

static void key(const char *name, WPARAM vk, int shift, int control) {
    put(name);
    put(":\r\n");
    hold(shift, control);
    line("  answer", (DWORD)SendMessageA(list, 0x0100u, vk, 1));
    hold(0, 0);
    states();
    view();
}

static void pages(const char *name, HWND parent, DWORD style, int height) {
    put("== ");
    put(name);
    put("\r\n");
    open(parent, style, height, 12);
    view();
    key("page.down.fresh", 0x22, 0, 0);
    key("page.down", 0x22, 0, 0);
    key("page.down.more", 0x22, 0, 0);
    key("page.down.last", 0x22, 0, 0);
    key("up", 0x26, 0, 0);
    key("page.up", 0x21, 0, 0);
    key("page.up.more", 0x21, 0, 0);
    key("page.up.first", 0x21, 0, 0);
    key("end", 0x23, 0, 0);
    key("home", 0x24, 0, 0);
    key("down", 0x28, 0, 0);
    key("shift.page.down", 0x22, 1, 0);
    key("ctrl.page.down", 0x22, 0, 1);
    DestroyWindow(list);
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listmouse: start\r\n");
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
    wc.class_name = "SakeMouseParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeMouseParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    shape("shape.150", parent, LVS_REPORT, 150, 5);
    shape("shape.400.many", parent, LVS_REPORT, 400, 40);
    shape("shape.border", parent, LVS_REPORT | 0x00800000u, 100, 40);
    clicks("multi", parent, LVS_REPORT);
    clicks("single", parent, LVS_REPORT | LVS_SINGLESEL);
    pages("pages.60", parent, LVS_REPORT, 60);
    pages("pages.100", parent, LVS_REPORT, 100);
    pages("pages.150.single", parent, LVS_REPORT | LVS_SINGLESEL, 150);
    put("listmouse: end\r\n");
    ExitProcess(42);
}
