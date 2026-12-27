/*
 * 列のある一覧 (comctl32 の SysListView32、LVS_REPORT) の行の位置と、ページ送りとスクロールが何をするかを問うゲスト。
 *
 * 隠れた一覧に列と項目を足し、行の矩形を書いてから、キーのメッセージを送って、後の選びと先頭の行を書く。絵は描かない。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT BOOL WINAPI MoveWindow(HWND hwnd, int x, int y, int width, int height, BOOL repaint);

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
/* TRUE なら LVN_ITEMCHANGING と ITEMCHANGED の中の先頭の行も書く。 */
static BOOL peek;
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
                if (peek) {
                    field("top", (DWORD)SendMessageA(list, 0x1027u, 0, 0));
                }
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

/* LVM_GETITEMRECT の LVIR_BOUNDS。 */
static void geometry(int item) {
    Box value = {0, 0, 0, 0};
    line("  answer", (DWORD)SendMessageA(list, 0x100Eu, (WPARAM)item, (LPARAM)&value));
    box("  bounds", &value);
}

static void shape(const char *name, HWND parent, DWORD style, int height, int count) {
    Box value;
    put("== ");
    put(name);
    put("\r\n");
    open(parent, style, height, count);
    GetClientRect(list, &value);
    box("client", &value);
    view();
    geometry(0);
    geometry(2);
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
    key("end.again", 0x23, 0, 0);
    geometry(11);
    geometry(0);
    logging = FALSE;
    put("delete.scrolled:\r\n");
    SendMessageA(list, LVM_DELETEITEM, 0, 0);
    view();
    SendMessageA(list, LVM_DELETEITEM, 10, 0);
    view();
    put("insert.scrolled:\r\n");
    insert(0, "first");
    view();
    put("select.scrolled:\r\n");
    {
        Item item = {0, 0, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED, NULL, 0, 0, 0};
        SendMessageA(list, LVM_SETITEMSTATE, 0, (LPARAM)&item);
    }
    view();
    logging = TRUE;
    key("down.from.hidden.focus", 0x28, 0, 0);
    logging = FALSE;
    SendMessageA(list, LVM_DELETEALLITEMS, 0, 0);
    put("delete.all:\r\n");
    view();
    logging = TRUE;
    DestroyWindow(list);
}

static void space_char(const char *name, WPARAM character) {
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, character, 1));
    states();
}

/* フォーカスだけを移す (スクロールするかも書く)。 */
static void focus(int item) {
    Item value = {0, 0, 0, LVIS_FOCUSED, LVIS_FOCUSED, NULL, 0, 0, 0};
    logging = FALSE;
    put("focus");
    field("item", (DWORD)item);
    put("\r\n");
    SendMessageA(list, LVM_SETITEMSTATE, (WPARAM)item, (LPARAM)&value);
    view();
    logging = TRUE;
}

/* 見えている行の外にフォーカスがあるときのキー、LVM_ENSUREVISIBLE、大きさの変更。 */
static void edges(HWND parent) {
    put("== edges\r\n");
    open(parent, LVS_REPORT, 60, 12);
    key("end", 0x23, 0, 0);
    focus(0);
    key("up.above.view", 0x26, 0, 0);
    key("page.up.above.view", 0x21, 0, 0);
    focus(0);
    key("page.down.above.view", 0x22, 0, 0);
    key("home", 0x24, 0, 0);
    focus(11);
    key("down.below.view", 0x28, 0, 0);
    key("page.down.below.view", 0x22, 0, 0);
    focus(11);
    key("page.up.below.view", 0x21, 0, 0);
    key("home.again", 0x24, 0, 0);
    focus(9);
    key("page.down.far.below", 0x22, 0, 0);
    /* LVM_ENSUREVISIBLE。 */
    line("ensure.0", (DWORD)SendMessageA(list, 0x1013u, 0, 0));
    view();
    line("ensure.7", (DWORD)SendMessageA(list, 0x1013u, 7, 0));
    view();
    line("ensure.7.partial", (DWORD)SendMessageA(list, 0x1013u, 7, 1));
    view();
    line("ensure.past", (DWORD)SendMessageA(list, 0x1013u, 12, 0));
    view();
    line("ensure.negative", (DWORD)SendMessageA(list, 0x1013u, (WPARAM)-1, 0));
    view();
    /* 高さ 60 は 3 行と 12 画素。4 行目は一部だけ見える。 */
    SendMessageA(list, 0x1013u, 0, 0);
    line("ensure.3.partial", (DWORD)SendMessageA(list, 0x1013u, 3, 1));
    view();
    line("ensure.4.partial", (DWORD)SendMessageA(list, 0x1013u, 4, 1));
    view();
    SendMessageA(list, 0x1013u, 0, 0);
    line("ensure.3", (DWORD)SendMessageA(list, 0x1013u, 3, 0));
    view();
    line("ensure.1.partial", (DWORD)SendMessageA(list, 0x1013u, 0, 1));
    view();
    /* 親が拒むキーはスクロールするか。 */
    veto = 1;
    key("end.veto", 0x23, 0, 0);
    veto = 0;
    key("end.before.resize", 0x23, 0, 0);
    logging = FALSE;
    put("taller:\r\n");
    MoveWindow(list, 0, 0, 200, 150, FALSE);
    view();
    put("all.fit:\r\n");
    MoveWindow(list, 0, 0, 200, 400, FALSE);
    view();
    put("shorter:\r\n");
    MoveWindow(list, 0, 0, 200, 40, FALSE);
    view();
    geometry(0);
    put("delete.to.few:\r\n");
    MoveWindow(list, 0, 0, 200, 60, FALSE);
    while (SendMessageA(list, LVM_GETITEMCOUNT, 0, 0) > 2) {
        SendMessageA(list, LVM_DELETEITEM, 0, 0);
    }
    view();
    geometry(0);
    logging = TRUE;
    key("up.after.delete", 0x26, 0, 0);
    DestroyWindow(list);
    /* 見えていないフォーカスに、空白と左右を送る。 */
    put("== off.view\r\n");
    open(parent, LVS_REPORT, 60, 12);
    focus(11);
    key("space", 0x20, 0, 0);
    key("ctrl.space", 0x20, 0, 1);
    put("char.space:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, ' ', 1));
    view();
    key("side", 0x25, 0, 0);
    /* WM_CHAR の空白を、見えている項目と見えていない項目に。 */
    put("char.shown:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, ' ', 1));
    view();
    focus(0);
    put("char.hidden:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, ' ', 1));
    view();
    states();
    put("char.hidden.again:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, ' ', 1));
    view();
    /* Ctrl と空白の後の空白の文字。 */
    key("ctrl.space.shown", 0x20, 0, 1);
    put("char.after.ctrl:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, ' ', 1));
    states();
    put("char.after.ctrl.again:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, ' ', 1));
    states();
    key("ctrl.space.once.more", 0x20, 0, 1);
    key("down.after.ctrl", 0x28, 0, 0);
    put("char.after.down:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, ' ', 1));
    states();
    /* 空白の文字を飲み込むのは何回か、何が飲み込まれるか。 */
    key("twice.first", 0x20, 0, 1);
    key("twice.second", 0x20, 0, 1);
    space_char("twice.char.1", ' ');
    space_char("twice.char.2", ' ');
    space_char("twice.char.3", ' ');
    key("tab.ctrl.space", 0x20, 0, 1);
    space_char("tab.char.tab", 0x09);
    space_char("tab.char.space", ' ');
    space_char("tab.char.again", ' ');
    key("shifted.ctrl.space", 0x20, 1, 1);
    space_char("shifted.char", ' ');
    key("answered.ctrl.space.first", 0x20, 0, 0);
    keyed = 1;
    key("answered.ctrl.space", 0x20, 0, 1);
    keyed = 0;
    space_char("answered.char", ' ');
    logging = FALSE;
    open(parent, LVS_REPORT, 60, 12);
    key("unfocused.ctrl.space", 0x20, 0, 1);
    focus(1);
    space_char("unfocused.char", ' ');
    space_char("unfocused.char.again", ' ');
    /* 移る前のフォーカスを手放すのを拒まれたキーはスクロールするか。 */
    key("home.shown", 0x24, 0, 0);
    veto = 1;
    key("end.refused", 0x23, 0, 0);
    veto = 0;
    DestroyWindow(list);
    /* 列の幅がクライアントより広い一覧。 */
    put("== wide\r\n");
    open(parent, LVS_REPORT, 60, 0);
    column("Wide", 300);
    logging = FALSE;
    {
        static char row[] = "row";
        int at;
        for (at = 0; at < 12; at++) {
            insert(at, row);
        }
    }
    logging = TRUE;
    {
        Box value;
        GetClientRect(list, &value);
        box("client", &value);
    }
    view();
    geometry(1);
    key("end", 0x23, 0, 0);
    DestroyWindow(list);
}

/* 何も無い所からの PageUp、1 行と 0 行の一覧のページ送り、通知の中の先頭の行。 */
static void small(HWND parent, const char *name, int height) {
    put("== ");
    put(name);
    put("\r\n");
    open(parent, LVS_REPORT, height, 12);
    view();
    key("page.up.fresh", 0x21, 0, 0);
    peek = TRUE;
    key("page.down", 0x22, 0, 0);
    key("page.down.again", 0x22, 0, 0);
    key("end", 0x23, 0, 0);
    key("page.up", 0x21, 0, 0);
    peek = FALSE;
    DestroyWindow(list);
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listpage: start\r\n");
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
    wc.class_name = "SakePageParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakePageParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    shape("shape.150", parent, LVS_REPORT, 150, 5);
    shape("shape.400.many", parent, LVS_REPORT, 400, 40);
    pages("pages.60", parent, LVS_REPORT, 60);
    pages("pages.100", parent, LVS_REPORT, 100);
    pages("pages.150.single", parent, LVS_REPORT | LVS_SINGLESEL, 150);
    edges(parent);
    small(parent, "rows.3", 48);
    small(parent, "rows.1", 20);
    small(parent, "rows.0", 10);
    put("listpage: end\r\n");
    ExitProcess(42);
}
