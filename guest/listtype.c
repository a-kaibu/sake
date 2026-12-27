/*
 * 列のある一覧 (comctl32 の SysListView32、LVS_REPORT) が文字を打って項目を探すときの動きを問うゲスト。
 *
 * 隠れた一覧に項目を足し、WM_CHAR を送るか投げて、親が受ける知らせ、後の選び、LVM_GETISEARCHSTRINGA の字を書く。
 * 時間切れは Sleep の後で投げた WM_CHAR をくみ出して問う。絵は描かない。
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
/* 親が LVN_INCREMENTALSEARCH の lvfi.lParam に書く値。 */
static BOOL replying;
/* 親が WM_NOTIFYFORMAT に NFR_UNICODE を答えるか。 */
static BOOL wide_parent;
static DWORD reply;

IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (wide_parent && msg == WM_NOTIFYFORMAT) {
        return 2;
    }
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
            /* LVN_INCREMENTALSEARCH は NMLVFINDITEM (NMHDR の後に始まりの位置と LVFINDINFO)。 */
            if (code == 0xFFFFFF5Eu) {
                const DWORD *words = (const DWORD *)((const Notify *)lparam + 1);
                field("start", words[0]);
                field("flags", words[1]);
                field("lparam", words[3]);
                field("pt.x", words[4]);
                field("pt.y", words[5]);
                field("direction", words[6]);
                put(" string=");
                if (wide_parent) {
                    const unsigned short *units = (const unsigned short *)words[2];
                    int at;
                    for (at = 0; units[at] != 0; at++) {
                        field("unit", units[at]);
                    }
                } else {
                    put((const char *)words[2]);
                }
                if (replying) {
                    ((DWORD *)((Notify *)lparam + 1))[3] = reply;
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
    /* LVM_GETTOPINDEX。 */
    field("top", (DWORD)SendMessageA(list, 0x1027u, 0, 0));
    put("\r\n");
}

static void hold(int shift, int control) {
    static unsigned char keys[256];
    GetKeyboardState(keys);
    keys[0x10] = shift ? 0x80 : 0;
    keys[0x11] = control ? 0x80 : 0;
    SetKeyboardState(keys);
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

IMPORT void WINAPI Sleep(DWORD ms);
IMPORT UINT WINAPI GetDoubleClickTime(void);

static char found[64];

static void searching(void) {
    int length = (int)SendMessageA(list, 0x1034u, 0, (LPARAM)found);
    put("  search");
    field("length", (DWORD)length);
    put(" string=");
    if (length > 0 && length < 63) {
        put(found);
    }
    put("\r\n");
}

static void typed(const char *name, WPARAM character) {
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0102u, character, 1));
    states();
    searching();
}

static void posted(const char *name, WPARAM character, DWORD wait) {
    MSG msg;
    put(name);
    put(":\r\n");
    Sleep(wait);
    PostMessageA(list, 0x0102u, character, 1);
    while (PeekMessageA(&msg, list, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    states();
    searching();
}

static void open(HWND parent, DWORD style) {
    static char names[][8] = {"apple", "banana", "bravo", "Bread", "bob", "cherry", "date", "1x", "apricot", "a b", "a-c"};
    int at;
    logging = FALSE;
    hold(0, 0);
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | style, 0, 0, 200, 100, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    column("Name", 120);
    for (at = 0; at < 11; at++) {
        insert(at, names[at]);
    }
    logging = TRUE;
}

/* 先頭の項目にフォーカスを置いて始める (フォーカスの無い一覧は文字で何もしない)。 */
static void begin(const char *name, HWND parent, DWORD style) {
    put("== ");
    put(name);
    put("\r\n");
    open(parent, style);
    quiet_state(0, LVIS_FOCUSED, LVIS_FOCUSED);
}

static void words(HWND parent, DWORD style) {
    put("== no.focus\r\n");
    open(parent, style);
    typed("b", 'b');
    DestroyWindow(list);

    begin("selected.others", parent, style);
    quiet_state(5, LVIS_SELECTED, LVIS_SELECTED);
    quiet_state(7, LVIS_SELECTED, LVIS_SELECTED);
    typed("c", 'c');
    typed("cz", 'z');
    DestroyWindow(list);

    begin("veto.old", parent, style);
    veto_only = 0;
    typed("b", 'b');
    veto_only = -1;
    typed("br", 'r');
    DestroyWindow(list);

    begin("prefix", parent, style);
    searching();
    typed("b", 'b');
    typed("br", 'r');
    typed("bre", 'e');
    typed("brex", 'x');
    typed("brexa", 'a');
    DestroyWindow(list);

    begin("cycle", parent, style);
    typed("b1", 'b');
    typed("b2", 'b');
    typed("b3", 'b');
    typed("b4", 'b');
    typed("b5", 'b');
    typed("b6.o", 'o');
    DestroyWindow(list);

    begin("case", parent, style);
    typed("upper.b", 'B');
    typed("upper.r", 'R');
    typed("upper.e", 'e');
    DestroyWindow(list);

    begin("from.focus", parent, style);
    quiet_state(2, LVIS_FOCUSED | LVIS_SELECTED, LVIS_SELECTED | LVIS_FOCUSED);
    typed("b", 'b');
    typed("a", 'a');
    DestroyWindow(list);

    begin("current.match", parent, style);
    quiet_state(2, LVIS_FOCUSED | LVIS_SELECTED, LVIS_SELECTED | LVIS_FOCUSED);
    typed("b", 'b');
    typed("br", 'r');
    DestroyWindow(list);

    begin("punctuation", parent, style);
    typed("a", 'a');
    typed("a.space", ' ');
    typed("a.space.b", 'b');
    DestroyWindow(list);

    begin("hyphen", parent, style);
    typed("a", 'a');
    typed("a-", '-');
    typed("a-c", 'c');
    DestroyWindow(list);

    begin("digit", parent, style);
    typed("1", '1');
    typed("1x", 'x');
    DestroyWindow(list);

    begin("none", parent, style);
    typed("z", 'z');
    typed("z.again", 'z');
    typed("b.after.z", 'b');
    DestroyWindow(list);

    begin("latin", parent, style);
    typed("e9", 0xE9u);
    typed("after.b", 'b');
    DestroyWindow(list);

    begin("controls", parent, style);
    typed("b", 'b');
    typed("backspace", 0x08);
    typed("after.backspace.r", 'r');
    typed("escape", 0x1B);
    typed("after.escape.d", 'd');
    typed("return", 0x0D);
    typed("after.return.c", 'c');
    typed("tab", 0x09);
    typed("after.tab.a", 'a');
    DestroyWindow(list);

    begin("key.between", parent, style);
    typed("b", 'b');
    put("down:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0100u, 0x28, 1));
    states();
    searching();
    typed("r", 'r');
    DestroyWindow(list);

    begin("focus.between", parent, style);
    typed("b", 'b');
    quiet_state(6, LVIS_FOCUSED, LVIS_FOCUSED);
    searching();
    typed("r", 'r');
    DestroyWindow(list);

    begin("held", parent, style);
    hold(1, 0);
    typed("shift.B", 'B');
    hold(0, 1);
    typed("ctrl.b", 'b');
    hold(0, 0);
    DestroyWindow(list);

    begin("veto", parent, style);
    veto = 1;
    typed("b", 'b');
    typed("br", 'r');
    veto = 0;
    typed("bre", 'e');
    DestroyWindow(list);
}

/* c と打ち、間に message を送ってから h と打つ。探す字は LVN_INCREMENTALSEARCH に出る。 */
static void between(const char *name, HWND parent, UINT message, WPARAM wparam) {
    begin(name, parent, LVS_REPORT);
    typed("c", 'c');
    put("between:\r\n");
    line("  answer", (DWORD)SendMessageA(list, message, wparam, 1));
    states();
    typed("h", 'h');
    DestroyWindow(list);
}

static void later(const char *name, HWND parent, DWORD wait) {
    begin(name, parent, LVS_REPORT);
    posted("c", 'c', 0);
    posted("h", 'h', wait);
    DestroyWindow(list);
}

static void replied(const char *name, HWND parent, DWORD value) {
    begin(name, parent, LVS_REPORT);
    replying = TRUE;
    reply = value;
    typed("c", 'c');
    replying = FALSE;
    typed("h", 'h');
    DestroyWindow(list);
}

static void items(HWND parent, const char *name, char *const *texts, int count) {
    int at;
    put("== ");
    put(name);
    put("\r\n");
    logging = FALSE;
    hold(0, 0);
    list = CreateWindowExA(0, "SysListView32", "", WS_CHILD | LVS_REPORT, 0, 0, 200, 100, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    column("Name", 120);
    for (at = 0; at < count; at++) {
        insert(at, texts[at]);
    }
    logging = TRUE;
    quiet_state(0, LVIS_FOCUSED, LVIS_FOCUSED);
}

/* c と打ち、親が答える (answered) か答えない WM_KEYDOWN を順に送ってから、x・y・h と打つ。 */
static void swallowed(const char *name, HWND parent, WPARAM vk, int answered, int control) {
    int at;
    begin(name, parent, LVS_REPORT);
    typed("c", 'c');
    hold(0, control);
    for (at = 0; answered >> at; at++) {
        put("keydown:\r\n");
        keyed = (answered >> at) & 1;
        line("  answer", (DWORD)SendMessageA(list, 0x0100u, vk, 1));
        keyed = 0;
    }
    hold(0, 0);
    typed("x", 'x');
    typed("y", 'y');
    typed("h", 'h');
    DestroyWindow(list);
}

static void rest(HWND parent) {
    static char bat[] = "bat", bbc[] = "bbc", bird[] = "bird", one[] = "x", upper[] = "\xC9" "clair", lower[] = "\xE9" "tude";
    static char *const doubled[] = {bat, bbc, bird};
    static char *const accents[] = {one, upper, lower};

    items(parent, "doubled", doubled, 3);
    typed("b", 'b');
    typed("bb", 'b');
    typed("bbc", 'c');
    DestroyWindow(list);

    items(parent, "doubled.case", doubled, 3);
    typed("b", 'b');
    typed("B", 'B');
    typed("Bb", 'b');
    DestroyWindow(list);

    items(parent, "accents", accents, 3);
    typed("e9", 0xE9u);
    typed("e9.e9", 0xE9u);
    typed("e9.e9.C9", 0xC9u);
    DestroyWindow(list);

    begin("ctrl.between", parent, LVS_REPORT);
    typed("c", 'c');
    hold(0, 1);
    typed("ctrl.x", 'x');
    hold(0, 0);
    typed("h", 'h');
    DestroyWindow(list);

    begin("keydown.answered", parent, LVS_REPORT);
    typed("c", 'c');
    keyed = 1;
    put("down:\r\n");
    line("  answer", (DWORD)SendMessageA(list, 0x0100u, 0x28, 1));
    keyed = 0;
    typed("h", 'h');
    DestroyWindow(list);

    begin("delete.between", parent, LVS_REPORT);
    typed("c", 'c');
    logging = FALSE;
    SendMessageA(list, LVM_DELETEITEM, 10, 0);
    logging = TRUE;
    typed("h", 'h');
    DestroyWindow(list);

    begin("insert.between", parent, LVS_REPORT);
    typed("c", 'c');
    logging = FALSE;
    insert(0, "zed");
    logging = TRUE;
    typed("h", 'h');
    DestroyWindow(list);


    swallowed("answered.f2", parent, 0x71, 1, 0);
    swallowed("answered.f2.twice", parent, 0x71, 3, 0);
    swallowed("answered.then.not", parent, 0x71, 1 | 0 | 4, 0);
    swallowed("answered.down", parent, 0x28, 1, 0);
    swallowed("control.space", parent, 0x20, 2, 1);
    swallowed("control.space.answered", parent, 0x20, 1, 1);

    wide_parent = TRUE;
    begin("wide.parent", parent, LVS_REPORT);
    typed("b", 'b');
    typed("br", 'r');
    typed("e9", 0xE9u);
    DestroyWindow(list);
    wide_parent = FALSE;

    begin("chain", parent, LVS_REPORT);
    posted("c", 'c', 0);
    posted("h", 'h', 700);
    posted("e", 'e', 700);
    DestroyWindow(list);
}

static void more(HWND parent) {
    static const WPARAM keys[] = {0x28, 0x26, 0x25, 0x27, 0x24, 0x23, 0x21, 0x22, 0x20, 0x0D, 0x1B, 0x09, 0x08, 0x2E, 0x2D, 0x71, 0x10, 0x11, 0x14, 0x43};
    static char names[] = "keydown.00";
    static unsigned char state[256];
    int at;
    for (at = 0; at < (int)(sizeof(keys) / sizeof(keys[0])); at++) {
        names[8] = "0123456789ABCDEF"[keys[at] >> 4];
        names[9] = "0123456789ABCDEF"[keys[at] & 15];
        between(names, parent, 0x0100u, keys[at]);
    }
    between("keyup", parent, 0x0101u, 0x28);
    between("char.backspace", parent, 0x0102u, 0x08);
    between("char.linefeed", parent, 0x0102u, 0x0A);
    between("char.ctrl.a", parent, 0x0102u, 0x01);
    between("char.delete", parent, 0x0102u, 0x7F);
    between("kill.focus", parent, 0x0008u, 0);
    between("set.focus", parent, 0x0007u, 0);

    begin("alt", parent, LVS_REPORT);
    GetKeyboardState(state);
    state[0x12] = 0x80;
    SetKeyboardState(state);
    typed("alt.c", 'c');
    state[0x11] = 0x80;
    SetKeyboardState(state);
    typed("ctrl.alt.d", 'd');
    state[0x11] = 0;
    state[0x12] = 0;
    SetKeyboardState(state);
    DestroyWindow(list);

    begin("space.first", parent, LVS_REPORT);
    typed("space", ' ');
    typed("a", 'a');
    DestroyWindow(list);

    begin("space.late", parent, LVS_REPORT);
    posted("a", 'a', 0);
    posted("space", ' ', 3000);
    DestroyWindow(list);

    begin("sent.late", parent, LVS_REPORT);
    typed("c", 'c');
    Sleep(3000);
    typed("h", 'h');
    DestroyWindow(list);

    replied("reply.6", parent, 6);
    replied("reply.0", parent, 0);
    replied("reply.minus.1", parent, 0xFFFFFFFFu);
    replied("reply.minus.2", parent, 0xFFFFFFFEu);
    replied("reply.past", parent, 100);
    later("wait.700", parent, 700);
    later("wait.900", parent, 900);
    later("wait.1100", parent, 1100);
    later("wait.1500", parent, 1500);
    later("wait.2200", parent, 2200);
    rest(parent);
    line("double.click", GetDoubleClickTime());
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listtype: start\r\n");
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
    wc.class_name = "SakeTypeParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeTypeParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    words(parent, LVS_REPORT);
    words(parent, LVS_REPORT | LVS_SINGLESEL);
    more(parent);

    begin("timeout", parent, LVS_REPORT);
    posted("c", 'c', 0);
    posted("h.soon", 'h', 100);
    posted("d.late", 'd', 3000);
    posted("b.late", 'b', 3000);
    posted("b.again.late", 'b', 3000);
    typed("sent.b", 'b');
    DestroyWindow(list);

    begin("empty.list", parent, LVS_REPORT);
    logging = FALSE;
    SendMessageA(list, LVM_DELETEALLITEMS, 0, 0);
    logging = TRUE;
    typed("a", 'a');
    DestroyWindow(list);

    begin("callback", parent, LVS_REPORT);
    {
        Item item = {LVIF_TEXT | LVIF_PARAM, 0, 0, 0, 0, NULL, 0, 0, 0};
        item.item = 1;
        item.text = (char *)-1;
        item.param = 77;
        logging = FALSE;
        SendMessageA(list, LVM_INSERTITEMA, 0, (LPARAM)&item);
        logging = TRUE;
        quiet_state(0, LVIS_FOCUSED, LVIS_FOCUSED);
    }
    typed("a", 'a');
    typed("as", 's');
    DestroyWindow(list);
    put("listtype: end\r\n");
    ExitProcess(42);
}
