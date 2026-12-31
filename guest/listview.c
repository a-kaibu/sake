/*
 * 列のある一覧 (comctl32 の SysListView32、LVS_REPORT) の状態と、親へ送る知らせを問うゲスト。
 *
 * 隠れた一覧に、列と項目を足し、文字を替え、選びとフォーカスを置き、消して、壊す。呼び出しごとに名前を書き、呼び出しの間に親が受けた
 * メッセージ (WM_NOTIFY は番号と NMLISTVIEW の欄) と、答えを書く。絵は描かない。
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

static void answer(const char *name, LRESULT value) {
    line(name, (DWORD)value);
}

static void call(const char *name, UINT message, WPARAM wparam, const void *lparam) {
    put(name);
    put(":\r\n");
    answer("  answer", SendMessageA(list, message, wparam, (LPARAM)lparam));
}

static void column(const char *name, int index, const char *text, int width) {
    Column column = {LVCF_FMT | LVCF_WIDTH | LVCF_TEXT, 0, 0, NULL, 0, 0};
    column.cx = width;
    column.text = text;
    call(name, LVM_INSERTCOLUMNA, (WPARAM)index, &column);
}

static void insert(const char *name, int index, char *text, LPARAM param) {
    Item item = {LVIF_TEXT | LVIF_PARAM, 0, 0, 0, 0, NULL, 0, 0, 0};
    item.item = index;
    item.text = text;
    item.param = param;
    call(name, LVM_INSERTITEMA, 0, &item);
}

static void set_state(const char *name, int index, UINT state, UINT mask) {
    Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
    item.state = state;
    item.state_mask = mask;
    call(name, LVM_SETITEMSTATE, (WPARAM)index, &item);
}

static void texts(const char *name) {
    static char buffer[32];
    int count = (int)SendMessageA(list, LVM_GETITEMCOUNT, 0, 0);
    int row;
    int sub;
    put(name);
    put(":\r\n");
    line("  count", (DWORD)count);
    line("  selected", (DWORD)SendMessageA(list, LVM_GETSELECTEDCOUNT, 0, 0));
    line("  next.selected", (DWORD)SendMessageA(list, LVM_GETNEXTITEM, (WPARAM)-1, LVNI_SELECTED));
    line("  next.focused", (DWORD)SendMessageA(list, LVM_GETNEXTITEM, (WPARAM)-1, LVNI_FOCUSED));
    for (row = 0; row < count; row++) {
        put("  row");
        field("state", (DWORD)SendMessageA(list, LVM_GETITEMSTATE, (WPARAM)row, 0xFF));
        for (sub = 0; sub < 2; sub++) {
            Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
            LRESULT length;
            item.subitem = sub;
            item.text = buffer;
            item.text_max = sizeof buffer;
            buffer[0] = 0;
            length = SendMessageA(list, LVM_GETITEMTEXTA, (WPARAM)row, (LPARAM)&item);
            put(" \"");
            put(buffer);
            put("\"");
            field("length", (DWORD)length);
        }
        put("\r\n");
    }
}

static void scenario(const char *name, HWND parent, DWORD style) {
    static char apple[] = "apple";
    static char banana[] = "banana";
    static char cherry[] = "cherry";
    static char ripe[] = "ripe";
    Item sub = {0, 0, 1, 0, 0, NULL, 0, 0, 0};
    put("== ");
    put(name);
    put("\r\n");
    logging = TRUE;
    list = NULL;
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | style, 0, 0, 200, 100, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    line("created", (DWORD)(list != NULL));
    column("column.0", 0, "Name", 80);
    column("column.1", 1, "State", 60);
    call("width.1", LVM_GETCOLUMNWIDTH, 1, NULL);
    insert("insert.0", 0, apple, 11);
    insert("insert.1", 1, cherry, 33);
    insert("insert.middle", 1, banana, 22);
    insert("insert.beyond", 99, apple, 44);
    sub.text = ripe;
    call("subitem", LVM_SETITEMTEXTA, 1, &sub);
    texts("texts");
    set_state("select.0", 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    set_state("select.0.again", 0, LVIS_SELECTED, LVIS_SELECTED);
    set_state("select.2", 2, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    texts("selected");
    set_state("unselect.all", -1, 0, LVIS_SELECTED);
    set_state("select.all", -1, LVIS_SELECTED, LVIS_SELECTED);
    texts("all");
    call("delete.2", LVM_DELETEITEM, 2, NULL);
    call("delete.none", LVM_DELETEITEM, 9, NULL);
    texts("deleted");
    call("delete.all", LVM_DELETEALLITEMS, 0, NULL);
    call("delete.all.empty", LVM_DELETEALLITEMS, 0, NULL);
    insert("insert.again", 0, apple, 11);
    put("destroy:\r\n");
    answer("  answer", DestroyWindow(list));
    logging = FALSE;
}

static void get(const char *name, int index, int sub, UINT mask, int max) {
    static char buffer[32];
    Item item = {0, 0, 0, 0, 0xFF, NULL, 0, 0, 0};
    buffer[0] = 0;
    item.mask = mask;
    item.item = index;
    item.subitem = sub;
    item.text = buffer;
    item.text_max = max;
    call(name, LVM_GETITEMA, 0, &item);
    put("  got \"");
    put(item.text == NULL || item.text == (char *)-1 ? "" : item.text);
    put("\"");
    field("state", item.state);
    field("param", (DWORD)item.param);
    field("own.buffer", (DWORD)(item.text == buffer));
    put("\r\n");
}

static void more(HWND parent) {
    static char one[] = "one";
    static char two[] = "two";
    static char three[] = "three";
    static char long_text[] = "0123456789";
    Item item = {LVIF_TEXT | LVIF_PARAM | LVIF_STATE, 0, 0, 0, 0, NULL, 0, 0, 0};
    put("== more\r\n");
    logging = TRUE;
    list = NULL;
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | LVS_REPORT, 0, 0, 200, 100, parent, (HMENU)8, GetModuleHandleA(NULL), NULL);
    column("column.0", 0, "Name", 80);
    column("column.1", 1, "State", 60);
    column("column.beyond", 9, "Far", 40);
    call("width.far", LVM_GETCOLUMNWIDTH, 2, NULL);
    call("width.none", LVM_GETCOLUMNWIDTH, 9, NULL);
    insert("insert.one", 0, one, 1);
    item.item = 1;
    item.state = LVIS_SELECTED | LVIS_FOCUSED;
    item.state_mask = LVIS_SELECTED | LVIS_FOCUSED;
    item.text = two;
    item.param = 2;
    call("insert.selected", LVM_INSERTITEMA, 0, &item);
    insert("insert.before", 0, three, 77);
    insert("insert.callback", 3, (char *)-1, 77);
    texts("shifted");
    get("get.all", 2, 0, LVIF_TEXT | LVIF_PARAM | LVIF_STATE, 32);
    get("get.short", 1, 0, LVIF_TEXT, 3);
    get("get.callback", 3, 0, LVIF_TEXT | LVIF_PARAM, 32);
    get("get.subitem", 3, 1, LVIF_TEXT, 32);
    get("get.none", 9, 0, LVIF_TEXT, 32);
    call("state.none", LVM_GETITEMSTATE, 9, (void *)0xFF);
    set_state("set.none", 9, LVIS_SELECTED, LVIS_SELECTED);
    {
        Item text = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
        text.text = long_text;
        call("text.none", LVM_SETITEMTEXTA, 9, &text);
        text.subitem = 5;
        call("text.no.column", LVM_SETITEMTEXTA, 0, &text);
    }
    item.mask = LVIF_TEXT | LVIF_PARAM;
    item.item = 1;
    item.text = long_text;
    item.param = 5;
    call("set.item", LVM_SETITEMA, 0, &item);
    call("set.item.same", LVM_SETITEMA, 0, &item);
    set_state("select.1", 1, LVIS_SELECTED, LVIS_SELECTED);
    set_state("select.all.partly", -1, LVIS_SELECTED, LVIS_SELECTED);
    set_state("unselect.one.unselected", 0, 0, LVIS_SELECTED);
    set_state("unselect.one.unselected", 0, 0, LVIS_SELECTED);
    call("next.after.0", LVM_GETNEXTITEM, 0, (void *)LVNI_SELECTED);
    call("next.after.last", LVM_GETNEXTITEM, 3, (void *)0);
    call("next.all.0", LVM_GETNEXTITEM, 0, (void *)0);
    veto = 1;
    set_state("veto", 0, 0, LVIS_SELECTED);
    call("vetoed.state", LVM_GETITEMSTATE, 0, (void *)0xFF);
    call("veto.delete", LVM_DELETEITEM, 0, NULL);
    veto = 0;
    texts("after.veto");
    set_state("focus.last", (int)SendMessageA(list, LVM_GETITEMCOUNT, 0, 0) - 1, LVIS_FOCUSED, LVIS_FOCUSED);
    call("delete.first", LVM_DELETEITEM, 0, NULL);
    texts("first.gone");
    call("delete.focused.last", LVM_DELETEITEM, (WPARAM)((int)SendMessageA(list, LVM_GETITEMCOUNT, 0, 0) - 1), NULL);
    texts("last.gone");
    suppress = 1;
    call("delete.all.suppressed", LVM_DELETEALLITEMS, 0, NULL);
    suppress = 0;
    texts("empty");
    DestroyWindow(list);
    logging = FALSE;
}

static void edges(HWND parent, const char *name, DWORD style) {
    static char one[] = "one";
    static char two[] = "two";
    static char three[] = "three";
    Item item = {LVIF_TEXT | LVIF_PARAM | LVIF_STATE, 0, 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED, NULL, 0, 0, 0};
    put("== ");
    put(name);
    put("\r\n");
    logging = TRUE;
    list = NULL;
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | style, 0, 0, 200, 100, parent, (HMENU)9, GetModuleHandleA(NULL), NULL);
    line("style", (DWORD)GetWindowLongA(list, -16));
    line("exstyle", (DWORD)GetWindowLongA(list, -20));
    column("column.0", 0, "Name", 80);
    insert("insert.one", 0, one, 1);
    set_state("select.one", 0, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    item.item = 1;
    item.text = two;
    item.param = 2;
    call("insert.focused", LVM_INSERTITEMA, 0, &item);
    insert("insert.three", 2, three, 3);
    veto_only = 2;
    set_state("veto.target", 2, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    texts("target.vetoed");
    veto_only = 1;
    set_state("veto.other", 2, LVIS_SELECTED | LVIS_FOCUSED, LVIS_SELECTED | LVIS_FOCUSED);
    texts("other.vetoed");
    veto_only = 0;
    set_state("veto.one.of.all", -1, LVIS_SELECTED, LVIS_SELECTED);
    set_state("veto.one.of.none", -1, 0, LVIS_SELECTED);
    veto_only = -1;
    texts("all.vetoed");
    set_state("unfocus", -1, 0, LVIS_FOCUSED);
    set_state("focus.two", 1, LVIS_FOCUSED, LVIS_FOCUSED);
    call("delete.0", LVM_DELETEITEM, 0, NULL);
    call("delete.1", LVM_DELETEITEM, 1, NULL);
    call("delete.only.focused", LVM_DELETEITEM, 0, NULL);
    texts("none");
    DestroyWindow(list);
    logging = FALSE;
}

/* 7-Zip File Manager は一覧を作り直す間、描き直しを止める。 */
static void redraw(HWND parent) {
    static char one[] = "one";
    put("== redraw\r\n");
    logging = TRUE;
    list = NULL;
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | 0x10000000u | LVS_REPORT, 0, 0, 200, 100, parent, (HMENU)10, GetModuleHandleA(NULL), NULL);
    column("column.0", 0, "Name", 80);
    call("redraw.off", 0xBu, 0, NULL);
    line("style", (DWORD)GetWindowLongA(list, -16));
    insert("insert.one", 0, one, 1);
    call("redraw.off.again", 0xBu, 0, NULL);
    call("redraw.on", 0xBu, 1, NULL);
    line("style", (DWORD)GetWindowLongA(list, -16));
    call("redraw.on.again", 0xBu, 1, NULL);
    texts("redrawn");
    DestroyWindow(list);
    logging = FALSE;
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listview: start\r\n");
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
    wc.class_name = "SakeListParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeListParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    scenario("report", parent, LVS_REPORT);
    scenario("single", parent, LVS_REPORT | LVS_SINGLESEL);
    more(parent);
    edges(parent, "edges", LVS_REPORT);
    edges(parent, "edges.single", LVS_REPORT | LVS_SINGLESEL);
    redraw(parent);
    put("listview: end\r\n");
    ExitProcess(42);
}
