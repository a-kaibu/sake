/*
 * 列のある一覧 (comctl32 の SysListView32、LVS_REPORT) がキーで何をするかを問うゲスト。
 *
 * 隠れた一覧に列と項目を足し、WM_KEYDOWN・WM_CHAR・WM_GETDLGCODE を送って、親が受ける知らせと、後の選びを書く。Shift と Ctrl は
 * SetKeyboardState で押しておく。絵は描かない。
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

static void open(HWND parent, DWORD style) {
    static char names[][8] = {"apple", "banana", "cherry", "date", "elder", "fig", "grape", "apricot"};
    int at;
    logging = FALSE;
    hold(0, 0);
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | style, 0, 0, 200, 100, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    column("Name", 120);
    for (at = 0; at < 8; at++) {
        insert(at, names[at]);
    }
    logging = TRUE;
}

static void key(const char *name, int shift, int control, WPARAM vk) {
    hold(shift, control);
    send(name, 0x0100u, vk);
    hold(0, 0);
}

/* LVM_SETITEMSTATE を知らせを書かずに呼ぶ。 */
static void quiet_state(int index, UINT bits, UINT mask) {
    Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
    item.state = bits;
    item.state_mask = mask;
    logging = FALSE;
    SendMessageA(list, LVM_SETITEMSTATE, (WPARAM)index, (LPARAM)&item);
    logging = TRUE;
}

static void mark(const char *name, int index) {
    put(name);
    put(":\r\n");
    /* LVM_SETSELECTIONMARK。 */
    line("  answer", (DWORD)SendMessageA(list, 0x1043u, 0, (LPARAM)index));
    states();
}

static void edges(const char *name, HWND parent, DWORD style) {
    put("== ");
    put(name);
    put("\r\n");

    open(parent, style);
    key("fresh.shift.down", 1, 0, 0x28);
    key("fresh.shift.down.more", 1, 0, 0x28);
    DestroyWindow(list);

    open(parent, style);
    key("fresh.shift.end", 1, 0, 0x23);
    DestroyWindow(list);

    open(parent, style);
    key("fresh.ctrl.down", 0, 1, 0x28);
    key("fresh.ctrl.end", 0, 1, 0x23);
    DestroyWindow(list);

    open(parent, style);
    key("fresh.left", 0, 0, 0x25);
    DestroyWindow(list);

    open(parent, style);
    key("fresh.right.ctrl", 0, 1, 0x27);
    DestroyWindow(list);

    open(parent, style);
    key("fresh.shift.up", 1, 0, 0x26);
    DestroyWindow(list);

    open(parent, style);
    key("fresh.space", 0, 0, 0x20);
    key("fresh.return", 0, 0, 0x0D);
    key("fresh.shift.space", 1, 0, 0x20);
    key("fresh.ctrl.space", 0, 1, 0x20);
    key("fresh.up", 0, 0, 0x26);
    quiet_state(0, 0, LVIS_SELECTED);
    key("up.at.top.unselected", 0, 0, 0x26);
    key("home.at.top.unselected", 0, 0, 0x24);
    key("shift.up.at.top", 1, 0, 0x26);
    key("ctrl.up.at.top", 0, 1, 0x26);
    key("space.on.unselected", 0, 0, 0x20);
    key("left.on.unselected", 0, 0, 0x25);
    quiet_state(0, 0, LVIS_SELECTED);
    key("shift.left", 1, 0, 0x25);
    key("ctrl.left", 0, 1, 0x25);
    key("down", 0, 0, 0x28);
    quiet_state(6, LVIS_SELECTED, LVIS_SELECTED);
    key("ctrl.shift.down.outside", 1, 1, 0x28);
    key("shift.down.outside", 1, 0, 0x28);
    key("shift.space", 1, 0, 0x20);
    key("ctrl.shift.space", 1, 1, 0x20);
    DestroyWindow(list);

    open(parent, style);
    key("char.down", 0, 0, 0x28);
    send("char.space", 0x0102u, ' ');
    send("char.return", 0x0102u, 0x0D);
    send("char.tab", 0x0102u, 0x09);
    send("char.escape", 0x0102u, 0x1B);
    send("char.backspace", 0x0102u, 0x08);
    keyed = 1;
    key("keydown.answered", 0, 0, 0x28);
    key("keydown.answered.return", 0, 0, 0x0D);
    keyed = 0;
    DestroyWindow(list);

    open(parent, style);
    key("veto.down", 0, 0, 0x28);
    veto_only = 0;
    key("veto.old", 0, 0, 0x28);
    veto_only = 2;
    key("veto.target", 0, 0, 0x28);
    veto_only = -1;
    quiet_state(0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    quiet_state(3, LVIS_SELECTED, LVIS_SELECTED);
    veto_only = 3;
    key("veto.other", 0, 0, 0x28);
    veto_only = 2;
    key("veto.shift", 1, 0, 0x23);
    veto_only = -1;
    veto = 1;
    key("veto.all.down", 0, 0, 0x28);
    key("veto.all.ctrl.space", 0, 1, 0x20);
    veto = 0;
    DestroyWindow(list);

    open(parent, style);
    key("mark.end", 0, 0, 0x23);
    key("mark.home", 0, 0, 0x24);
    key("mark.down", 0, 0, 0x28);
    key("mark.down.more", 0, 0, 0x28);
    key("mark.down.third", 0, 0, 0x28);
    logging = FALSE;
    SendMessageA(list, LVM_DELETEITEM, 6, 0);
    put("delete.after.mark:\r\n");
    states();
    SendMessageA(list, LVM_DELETEITEM, 0, 0);
    put("delete.before.mark:\r\n");
    states();
    insert(0, "new");
    put("insert.before.mark:\r\n");
    states();
    SendMessageA(list, LVM_DELETEITEM, 3, 0);
    put("delete.mark:\r\n");
    states();
    logging = TRUE;
    mark("set.mark.1", 1);
    mark("set.mark.past", 40);
    mark("set.mark.none", -1);
    key("shift.down.without.mark", 1, 0, 0x28);
    mark("set.mark.5", 5);
    key("shift.down.from.mark", 1, 0, 0x28);
    DestroyWindow(list);
}

static void again(const char *name, HWND parent, DWORD style) {
    put("== ");
    put(name);
    put("\r\n");

    open(parent, style);
    quiet_state(0, LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    key("unselected.up.at.top", 0, 0, 0x26);
    key("unselected.home.at.top", 0, 0, 0x24);
    quiet_state(0, 0, LVIS_SELECTED);
    key("unselected.ctrl.home", 0, 1, 0x24);
    key("unselected.shift.home", 1, 0, 0x24);
    DestroyWindow(list);

    open(parent, style);
    send("char.space.without.focus", 0x0102u, ' ');
    quiet_state(2, LVIS_FOCUSED, LVIS_FOCUSED);
    quiet_state(5, LVIS_SELECTED, LVIS_SELECTED);
    send("char.space.unselected", 0x0102u, ' ');
    quiet_state(2, 0, LVIS_SELECTED);
    hold(0, 1);
    send("char.space.ctrl", 0x0102u, ' ');
    hold(1, 0);
    send("char.space.shift", 0x0102u, ' ');
    hold(0, 0);
    DestroyWindow(list);

    open(parent, style);
    key("veto.first", 0, 0, 0x28);
    veto_only = 0;
    key("veto.shift.old", 1, 0, 0x28);
    key("veto.ctrl.old", 0, 1, 0x28);
    veto_only = -1;
    DestroyWindow(list);

    open(parent, style);
    key("last.end", 0, 0, 0x23);
    logging = FALSE;
    SendMessageA(list, LVM_DELETEITEM, 7, 0);
    put("delete.last.mark:\r\n");
    states();
    logging = TRUE;
    key("first.home", 0, 0, 0x24);
    logging = FALSE;
    SendMessageA(list, LVM_DELETEITEM, 0, 0);
    put("delete.first.mark:\r\n");
    states();
    logging = TRUE;
    DestroyWindow(list);

    open(parent, style);
    key("mid.down", 0, 0, 0x28);
    key("mid.down.more", 0, 0, 0x28);
    logging = FALSE;
    insert(1, "at");
    put("insert.at.mark:\r\n");
    states();
    logging = TRUE;
    mark("set.mark.elsewhere", 5);
    send("char.space.elsewhere", 0x0102u, ' ');
    mark("set.mark.none", -1);
    key("shift.space.without.mark", 1, 0, 0x20);
    mark("set.mark.none.again", -1);
    key("home.from.mid", 0, 0, 0x24);
    key("home.at.top.selected", 0, 0, 0x24);
    key("end.from.top", 0, 0, 0x23);
    key("end.at.bottom.selected", 0, 0, 0x23);
    hold(1, 0);
    send("shift.return", 0x0100u, 0x0D);
    hold(0, 1);
    send("ctrl.return", 0x0100u, 0x0D);
    hold(0, 0);
    DestroyWindow(list);
}

static void scenario(const char *name, HWND parent, DWORD style, int height) {
    static char names[][8] = {"apple", "banana", "cherry", "date", "elder", "fig", "grape", "apricot"};
    int at;
    put("== ");
    put(name);
    put("\r\n");
    logging = FALSE;
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | style, 0, 0, 200, height, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    column("Name", 120);
    for (at = 0; at < 8; at++) {
        insert(at, names[at]);
    }
    logging = TRUE;
    hold(0, 0);
    send("dlgcode", 0x0087u, 0);
    send("down.from.none", 0x0100u, 0x28);
    send("down", 0x0100u, 0x28);
    send("up", 0x0100u, 0x26);
    send("up.at.top", 0x0100u, 0x26);
    send("end", 0x0100u, 0x23);
    send("down.at.bottom", 0x0100u, 0x28);
    send("home", 0x0100u, 0x24);
    send("left", 0x0100u, 0x25);
    send("right", 0x0100u, 0x27);
    send("space", 0x0100u, 0x20);
    hold(1, 0);
    send("shift.down", 0x0100u, 0x28);
    send("shift.down.more", 0x0100u, 0x28);
    send("shift.up", 0x0100u, 0x26);
    hold(0, 1);
    send("ctrl.down", 0x0100u, 0x28);
    send("ctrl.space", 0x0100u, 0x20);
    send("ctrl.space.again", 0x0100u, 0x20);
    send("ctrl.a", 0x0100u, 0x41);
    hold(0, 0);
    send("return", 0x0100u, 0x0D);
    send("escape", 0x0100u, 0x1B);
    send("tab", 0x0100u, 0x09);
    send("f2", 0x0100u, 0x71);
    send("delete", 0x0100u, 0x2E);
    send("keyup", 0x0101u, 0x28);
    send("home.again", 0x0100u, 0x24);
    hold(0, 1);
    send("ctrl.down.2", 0x0100u, 0x28);
    send("ctrl.down.3", 0x0100u, 0x28);
    hold(0, 0);
    send("space.unselected", 0x0100u, 0x20);
    hold(0, 1);
    send("ctrl.down.4", 0x0100u, 0x28);
    hold(1, 0);
    send("shift.down.after.ctrl", 0x0100u, 0x28);
    send("shift.end", 0x0100u, 0x23);
    send("shift.home", 0x0100u, 0x24);
    send("shift.down.from.top", 0x0100u, 0x28);
    hold(0, 0);
    put_state("set.6", 6);
    hold(1, 0);
    send("shift.up.after.set", 0x0100u, 0x26);
    send("shift.up.again", 0x0100u, 0x26);
    hold(1, 1);
    send("ctrl.shift.down", 0x0100u, 0x28);
    hold(0, 0);
    send("end.again", 0x0100u, 0x23);
    hold(1, 0);
    send("shift.up.from.end", 0x0100u, 0x26);
    send("shift.up.from.end.more", 0x0100u, 0x26);
    hold(0, 0);
    send("down.collapse", 0x0100u, 0x28);
    SendMessageA(list, LVM_DELETEALLITEMS, 0, 0);
    send("empty.down", 0x0100u, 0x28);
    send("empty.return", 0x0100u, 0x0D);
    logging = FALSE;
    DestroyWindow(list);
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listkeys: start\r\n");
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
    wc.class_name = "SakeKeysParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeKeysParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    scenario("report", parent, LVS_REPORT, 100);
    scenario("single", parent, LVS_REPORT | LVS_SINGLESEL, 100);
    scenario("tall", parent, LVS_REPORT, 400);
    edges("edges", parent, LVS_REPORT);
    edges("edges.single", parent, LVS_REPORT | LVS_SINGLESEL);
    again("again", parent, LVS_REPORT);
    again("again.single", parent, LVS_REPORT | LVS_SINGLESEL);
    put("listkeys: end\r\n");
    ExitProcess(42);
}
