/*
 * 木の一覧 (comctl32 の SysTreeView32) がメッセージとキーで何をするかを問うゲスト。
 *
 * 隠れた木に項目を足し、TVM_* と WM_KEYDOWN・WM_CHAR・WM_GETDLGCODE を送って、親が受ける知らせ、答え、後の項目の並びと状態を
 * 書く。項目は lParam の番号で名指す。Shift と Ctrl は SetKeyboardState で押しておく。
 */
#include "out.h"
#include "user.h"

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
/* x64 の user32 の鍵盤の状態は、x64 のゲストでは押していないまま測る (Shift と Ctrl の場面は 32 ビット版で測る)。 */
#ifdef _WIN64
#define SetKeyboardState(keys) ((void)(keys))
#define GetKeyboardState(keys) ((void)(keys))
#else
IMPORT BOOL WINAPI SetKeyboardState(unsigned char *keys);
IMPORT BOOL WINAPI GetKeyboardState(unsigned char *keys);
#endif
IMPORT HWND WINAPI SetFocus(HWND hwnd);

#define WM_NOTIFY 0x004Eu
#define WS_CHILD 0x40000000u
#define ICC_TREEVIEW_CLASSES 0x0002u

#define TV_FIRST 0x1100u
#define TVM_INSERTITEMA (TV_FIRST + 0u)
#define TVM_DELETEITEM (TV_FIRST + 1u)
#define TVM_EXPAND (TV_FIRST + 2u)
#define TVM_GETCOUNT (TV_FIRST + 5u)
#define TVM_GETINDENT (TV_FIRST + 6u)
#define TVM_GETNEXTITEM (TV_FIRST + 10u)
#define TVM_SELECTITEM (TV_FIRST + 11u)
#define TVM_GETITEMA (TV_FIRST + 12u)
#define TVM_SETITEMA (TV_FIRST + 13u)
#define TVM_GETVISIBLECOUNT (TV_FIRST + 16u)
#define TVM_SORTCHILDREN (TV_FIRST + 19u)
#define TVM_ENSUREVISIBLE (TV_FIRST + 20u)
#define TVM_GETITEMHEIGHT (TV_FIRST + 28u)
#define TVM_GETITEMSTATE (TV_FIRST + 39u)

#define TVIF_TEXT 0x0001u
#define TVIF_IMAGE 0x0002u
#define TVIF_PARAM 0x0004u
#define TVIF_STATE 0x0008u
#define TVIF_HANDLE 0x0010u
#define TVIF_CHILDREN 0x0040u

typedef struct {
    UINT mask;
    HANDLE item;
    UINT state;
    UINT state_mask;
    char *text;
    int text_max;
    int image;
    int selected_image;
    int children;
    LPARAM param;
} Item;

typedef struct {
    HANDLE parent;
    HANDLE after;
    Item item;
} Insert;

typedef struct {
    HWND from;
    UINT_PTR id;
    UINT code;
} Notify;

typedef struct {
    Notify header;
    UINT action;
    Item old_item;
    Item new_item;
    POINT drag;
} TreeNotify;

typedef struct {
    Notify header;
    Item item;
} DispInfo;

static HWND tree;
static BOOL logging;
/* 親が知らせに返す答え (TVN_SELCHANGING・TVN_ITEMEXPANDING・TVN_KEYDOWN)。 */
static LRESULT veto_select;
static LRESULT veto_expand;
static LRESULT keyed;
/* 名前の文字で lParam の番号を引く。 */
static HANDLE items[64];

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void side(const char *name, const Item *item) {
    put(" ");
    put(name);
    put("[");
    field("mask", item->mask);
    field("param", item->item == NULL ? 0u : (DWORD)item->param);
    field("state", item->state);
    put(" ]");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == WM_NOTIFY) {
        const TreeNotify *notify = (const TreeNotify *)lparam;
        DWORD code = notify->header.code;
        put("  notify");
        field("code", code);
        /* TVN_SELCHANGINGA(-401)・SELCHANGEDA(-402)・ITEMEXPANDINGA(-405)・ITEMEXPANDEDA(-406) は NMTREEVIEW。 */
        if (code == 0xFFFFFE6Fu || code == 0xFFFFFE6Eu || code == 0xFFFFFE6Bu || code == 0xFFFFFE6Au) {
            field("action", notify->action);
            side("old", &notify->old_item);
            side("new", &notify->new_item);
        }
        /* TVN_DELETEITEMA(-409) で定まるのは old の項目と lParam だけ。 */
        if (code == 0xFFFFFE67u) {
            field("param", (DWORD)notify->old_item.param);
        }
        /* TVN_GETDISPINFOA(-403)。 */
        if (code == 0xFFFFFE6Du) {
            DispInfo *info = (DispInfo *)lparam;
            field("mask", info->item.mask);
            field("param", (DWORD)info->item.param);
            if ((info->item.mask & TVIF_TEXT) != 0) {
                static char asked[] = "asked";
                field("max", (DWORD)info->item.text_max);
                info->item.text = asked;
            }
            if ((info->item.mask & TVIF_CHILDREN) != 0) {
                info->item.children = 1;
            }
            if ((info->item.mask & TVIF_IMAGE) != 0) {
                info->item.image = 3;
            }
        }
        /* TVN_KEYDOWN(-412) は詰めた NMTVKEYDOWN。 */
        if (code == 0xFFFFFE64u) {
            const unsigned short *keys = (const unsigned short *)((const Notify *)lparam + 1);
            field("vk", keys[0]);
        }
        put("\r\n");
        if (code == 0xFFFFFE6Fu) {
            return veto_select;
        }
        if (code == 0xFFFFFE6Bu) {
            return veto_expand;
        }
        if (code == 0xFFFFFE64u) {
            return keyed;
        }
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 項目の番号 (lParam)。 */
static DWORD number(HANDLE item) {
    Item got = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    BOOL was = logging;
    DWORD answer = 0;
    if (item == NULL) {
        return 0;
    }
    got.mask = TVIF_PARAM | TVIF_HANDLE;
    got.item = item;
    logging = FALSE;
    if (SendMessageA(tree, TVM_GETITEMA, 0, (LPARAM)&got)) {
        answer = (DWORD)got.param;
    } else {
        answer = 0xDEADu;
    }
    logging = was;
    return answer;
}

static HANDLE next(UINT which, HANDLE from) {
    return (HANDLE)SendMessageA(tree, TVM_GETNEXTITEM, which, (LPARAM)from);
}

/* 項目の並び (深さ優先) と状態、選び、最初に見える項目。 */
static void walk(HANDLE item) {
    while (item != NULL) {
        put(" ");
        put_hex(number(item));
        put(":");
        put_hex((DWORD)SendMessageA(tree, TVM_GETITEMSTATE, (WPARAM)item, 0xFFFF));
        if (next(4u, item) != NULL) {
            put(" (");
            walk(next(4u, item));
            put(" )");
        }
        item = next(1u, item);
    }
}

static void shown(void) {
    BOOL was = logging;
    logging = FALSE;
    put("  items");
    walk(next(0u, NULL));
    field("caret", number(next(9u, NULL)));
    field("top", number(next(5u, NULL)));
    field("count", (DWORD)SendMessageA(tree, TVM_GETCOUNT, 0, 0));
    put("\r\n");
    logging = was;
}

static HANDLE insert(HANDLE parent, HANDLE after, char *text, int param, UINT extra, int children) {
    Insert insert = {0, 0, {TVIF_TEXT | TVIF_PARAM, 0, 0, 0, 0, 0, 0, 0, 0, 0}};
    insert.parent = parent;
    insert.after = after;
    insert.item.mask |= extra;
    insert.item.text = text;
    insert.item.param = param;
    insert.item.children = children;
    items[param] = (HANDLE)SendMessageA(tree, TVM_INSERTITEMA, 0, (LPARAM)&insert);
    return items[param];
}

/*
 * 1 cherry ( 4 date 5 elder ( 7 grape ) 6 fig )
 * 2 apple
 * 3 banana ( 8 kiwi )
 */
static void fill(void) {
    HANDLE cherry = insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "cherry", 1, 0, 0);
    HANDLE elder;
    insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "apple", 2, 0, 0);
    insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "banana", 3, 0, 0);
    insert(cherry, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "date", 4, 0, 0);
    elder = insert(cherry, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "elder", 5, 0, 0);
    insert(cherry, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "fig", 6, 0, 0);
    insert(elder, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "grape", 7, 0, 0);
    insert(items[3], (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "kiwi", 8, 0, 0);
}

static void open(HWND parent, DWORD style, int height) {
    logging = FALSE;
    tree = CreateWindowExA(0, "SysTreeView32", "", WS_CHILD | style, 0, 0, 200, height, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    fill();
    logging = TRUE;
}

static void send(const char *name, UINT message, WPARAM wparam, LPARAM lparam) {
    DWORD answer;
    put(name);
    put(":\r\n");
    answer = (DWORD)SendMessageA(tree, message, wparam, lparam);
    line("  answer", answer);
    shown();
}

static void hold(int shift, int control) {
    static unsigned char keys[256];
    GetKeyboardState(keys);
    keys[0x10] = shift ? 0x80 : 0;
    keys[0x11] = control ? 0x80 : 0;
    SetKeyboardState(keys);
}

static void key(const char *name, int shift, int control, WPARAM vk) {
    hold(shift, control);
    send(name, 0x0100u, vk, 1);
    hold(0, 0);
}

static void messages(HWND parent, DWORD style) {
    open(parent, style, 100);
    put("fresh:\r\n");
    shown();
    line("  indent", (DWORD)SendMessageA(tree, TVM_GETINDENT, 0, 0));
    line("  height", (DWORD)SendMessageA(tree, TVM_GETITEMHEIGHT, 0, 0));
    line("  visible", (DWORD)SendMessageA(tree, TVM_GETVISIBLECOUNT, 0, 0));
    send("expand.cherry", TVM_EXPAND, 2, (LPARAM)items[1]);
    send("expand.cherry.again", TVM_EXPAND, 2, (LPARAM)items[1]);
    send("expand.leaf", TVM_EXPAND, 2, (LPARAM)items[2]);
    send("select.date", TVM_SELECTITEM, 9, (LPARAM)items[4]);
    send("select.date.again", TVM_SELECTITEM, 9, (LPARAM)items[4]);
    send("collapse.cherry.over.selection", TVM_EXPAND, 1, (LPARAM)items[1]);
    send("toggle.cherry", TVM_EXPAND, 3, (LPARAM)items[1]);
    send("collapse.reset", TVM_EXPAND, 0x8001u, (LPARAM)items[1]);
    send("select.grape.hidden", TVM_SELECTITEM, 9, (LPARAM)items[7]);
    send("select.none", TVM_SELECTITEM, 9, 0);
    veto_select = 1;
    send("select.vetoed", TVM_SELECTITEM, 9, (LPARAM)items[2]);
    veto_select = 0;
    veto_expand = 1;
    send("expand.vetoed", TVM_EXPAND, 2, (LPARAM)items[3]);
    veto_expand = 0;
    send("sort.cherry", TVM_SORTCHILDREN, 0, (LPARAM)items[1]);
    send("sort.root", TVM_SORTCHILDREN, 0, (LPARAM)(int)0xFFFF0000u);
    send("ensure.kiwi", TVM_ENSUREVISIBLE, 0, (LPARAM)items[8]);
    send("select.banana", TVM_SELECTITEM, 9, (LPARAM)items[3]);
    send("delete.banana", TVM_DELETEITEM, 0, (LPARAM)items[3]);
    send("delete.all", TVM_DELETEITEM, 0, (LPARAM)(int)0xFFFF0000u);
    DestroyWindow(tree);
}

static void keys(HWND parent, DWORD style) {
    open(parent, style, 100);
    send("dlgcode", 0x0087u, 0, 0);
    key("down.from.none", 0, 0, 0x28);
    key("down", 0, 0, 0x28);
    key("up", 0, 0, 0x26);
    key("up.at.top", 0, 0, 0x26);
    key("right.closed", 0, 0, 0x27);
    key("right.open", 0, 0, 0x27);
    key("left.leaf", 0, 0, 0x25);
    key("left.open", 0, 0, 0x25);
    key("left.closed.root", 0, 0, 0x25);
    key("plus", 0, 0, 0x6B);
    key("minus", 0, 0, 0x6D);
    key("multiply", 0, 0, 0x6A);
    key("end", 0, 0, 0x23);
    key("home", 0, 0, 0x24);
    key("next", 0, 0, 0x22);
    key("next.more", 0, 0, 0x22);
    key("prior", 0, 0, 0x21);
    key("back.child", 0, 0, 0x08);
    key("back.again", 0, 0, 0x08);
    key("ctrl.down", 0, 1, 0x28);
    key("ctrl.up", 0, 1, 0x26);
    key("shift.down", 1, 0, 0x28);
    key("space", 0, 0, 0x20);
    key("return", 0, 0, 0x0D);
    send("char.f", 0x0102u, 'f', 1);
    send("char.a", 0x0102u, 'a', 1);
    send("char.return", 0x0102u, 0x0D, 1);
    keyed = 1;
    key("keydown.answered", 0, 0, 0x28);
    keyed = 0;
    veto_select = 1;
    key("vetoed.down", 0, 0, 0x28);
    veto_select = 0;
    DestroyWindow(tree);
}

static void callbacks(HWND parent) {
    Item got = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    static char text[32];
    HANDLE item;
    put("== callbacks\r\n");
    logging = FALSE;
    tree = CreateWindowExA(0, "SysTreeView32", "", WS_CHILD | 0x0007u, 0, 0, 200, 100, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    item = insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, (char *)-1, 9, TVIF_IMAGE | TVIF_CHILDREN, -1);
    logging = TRUE;
    got.mask = TVIF_TEXT | TVIF_CHILDREN | TVIF_IMAGE | TVIF_HANDLE;
    got.item = item;
    got.text = text;
    got.text_max = 32;
    send("get", TVM_GETITEMA, 0, (LPARAM)&got);
    line("  children", (DWORD)got.children);
    line("  samebuffer", (DWORD)(got.text == text));
    line("  firstbyte", (DWORD)text[0]);
    line("  image", (DWORD)got.image);
    put("  text=");
    put(got.text);
    put("\r\n");
    send("expand.empty", TVM_EXPAND, 2, (LPARAM)item);
    DestroyWindow(tree);
}

/* 項目の矩形 (text が真なら名前の所だけ)。 */
static void rect(const char *name, HANDLE item, BOOL text) {
    union {
        HANDLE item;
        LONG edges[4];
    } into = {0};
    LRESULT answer;
    into.item = item;
    logging = FALSE;
    answer = SendMessageA(tree, TV_FIRST + 4u, (WPARAM)text, (LPARAM)&into);
    logging = TRUE;
    put(name);
    put(":");
    field("answer", (DWORD)answer);
    if (answer) {
        field("left", (DWORD)into.edges[0]);
        field("top", (DWORD)into.edges[1]);
        field("right", (DWORD)into.edges[2]);
        field("bottom", (DWORD)into.edges[3]);
    }
    put("\r\n");
}

typedef struct {
    POINT point;
    UINT flags;
    HANDLE item;
} Hit;

/* TVM_HITTEST。 */
static void hit(int x, int y) {
    Hit at = {{0, 0}, 0, 0};
    HANDLE answer;
    at.point.x = x;
    at.point.y = y;
    logging = FALSE;
    answer = (HANDLE)SendMessageA(tree, TV_FIRST + 17u, 0, (LPARAM)&at);
    put("hit");
    field("x", (DWORD)x);
    field("y", (DWORD)y);
    field("flags", at.flags);
    field("item", number(at.item));
    field("answer", number(answer));
    put("\r\n");
    logging = TRUE;
}

static void relative(const char *name, UINT which, int from) {
    put(name);
    put(":");
    field("item", number(next(which, items[from])));
    put("\r\n");
}

static void text_of(int from) {
    Item got = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    static char text[32];
    int at;
    for (at = 0; at < 32; at++) {
        text[at] = 'x';
    }
    text[31] = 0;
    got.mask = TVIF_TEXT | TVIF_HANDLE | TVIF_CHILDREN;
    got.item = items[from];
    got.text = text;
    got.text_max = from == 3 ? 4 : 32;
    logging = FALSE;
    put("text:");
    field("answer", (DWORD)SendMessageA(tree, TVM_GETITEMA, 0, (LPARAM)&got));
    field("children", (DWORD)got.children);
    put(" ");
    put(got.text);
    put("\r\n");
    logging = TRUE;
}

static void searching(const char *name) {
    static char typed[64];
    DWORD length;
    typed[0] = 0;
    length = (DWORD)SendMessageA(tree, TV_FIRST + 23u, 0, (LPARAM)typed);
    put(name);
    put(":");
    field("length", length);
    put(" ");
    put(typed);
    put("\r\n");
}

static void layout(HWND parent, DWORD style) {
    int at;
    open(parent, style, 100);
    logging = FALSE;
    SendMessageA(tree, TVM_EXPAND, 2, (LPARAM)items[1]);
    logging = TRUE;
    for (at = 1; at <= 8; at++) {
        text_of(at);
        rect("whole", items[at], FALSE);
        rect("text", items[at], TRUE);
    }
    for (at = 0; at < 6; at++) {
        static const int xs[6] = {2, 12, 25, 45, 100, 199};
        hit(xs[at], 8);
        hit(xs[at], 30);
    }
    hit(30, 95);
    hit(-1, 8);
    hit(200, 8);
    hit(30, -1);
    hit(30, 100);
    relative("nextvisible.cherry", 6u, 1);
    relative("nextvisible.fig", 6u, 6);
    relative("nextvisible.banana", 6u, 3);
    relative("previousvisible.apple", 7u, 2);
    relative("parent.grape", 3u, 7);
    relative("previous.elder", 2u, 5);
    relative("lastvisible", 10u, 1);
    send("firstvisible.elder", TVM_SELECTITEM, 5, (LPARAM)items[5]);
    rect("whole", items[1], FALSE);
    rect("text", items[5], TRUE);
    send("drophilite", TVM_SELECTITEM, 8, (LPARAM)items[6]);
    send("set.indent", TV_FIRST + 7u, 40, 0);
    line("  indent", (DWORD)SendMessageA(tree, TVM_GETINDENT, 0, 0));
    send("set.indent.zero", TV_FIRST + 7u, 0, 0);
    line("  indent", (DWORD)SendMessageA(tree, TVM_GETINDENT, 0, 0));
    send("set.height", TV_FIRST + 27u, 31, 0);
    line("  height", (DWORD)SendMessageA(tree, TVM_GETITEMHEIGHT, 0, 0));
    send("set.height.default", TV_FIRST + 27u, (WPARAM)-1, 0);
    line("  height", (DWORD)SendMessageA(tree, TVM_GETITEMHEIGHT, 0, 0));
    logging = FALSE;
    insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0001u, "zebra", 9, 0, 0);
    insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0003u, "bean", 10, 0, 0);
    insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, items[2], "after", 11, 0, 0);
    put("inserted:\r\n");
    shown();
    logging = TRUE;
    DestroyWindow(tree);
}

static void typing(HWND parent, DWORD style) {
    open(parent, style, 200);
    logging = FALSE;
    SendMessageA(tree, TVM_EXPAND, 2, (LPARAM)items[1]);
    SendMessageA(tree, TVM_SELECTITEM, 9, (LPARAM)items[1]);
    logging = TRUE;
    SetFocus(tree);
    send("type.f", 0x0102u, 'f', 1);
    searching("search.f");
    send("type.i", 0x0102u, 'i', 1);
    searching("search.fi");
    send("type.space", 0x0102u, ' ', 1);
    searching("search.space");
    send("type.b", 0x0102u, 'b', 1);
    searching("search.b");
    SetFocus(parent);
    DestroyWindow(tree);
}

/* 端の場合: 次の兄弟の無い項目の削除、畳んだ項目の畳み、畳んだ中の選び、子の無い申告、葉や畳んだ子の上のキー。 */
static void edges(HWND parent) {
    open(parent, 0x0007u, 100);
    put("fresh:\r\n");
    send("collapse.closed", TVM_EXPAND, 1, (LPARAM)items[1]);
    send("collapse.leaf", TVM_EXPAND, 1, (LPARAM)items[2]);
    send("toggle.leaf", TVM_EXPAND, 3, (LPARAM)items[2]);
    key("up.from.none", 0, 0, 0x26);
    send("select.grape.closed", TVM_SELECTITEM, 9, (LPARAM)items[7]);
    send("select.banana", TVM_SELECTITEM, 9, (LPARAM)items[3]);
    send("delete.last.sibling", TVM_DELETEITEM, 0, (LPARAM)items[3]);
    send("expand.cherry", TVM_EXPAND, 2, (LPARAM)items[1]);
    send("select.fig", TVM_SELECTITEM, 9, (LPARAM)items[6]);
    send("delete.fig", TVM_DELETEITEM, 0, (LPARAM)items[6]);
    send("select.grape", TVM_SELECTITEM, 9, (LPARAM)items[7]);
    send("delete.only.child", TVM_DELETEITEM, 0, (LPARAM)items[7]);
    key("right.on.leaf", 0, 0, 0x27);
    key("minus.on.leaf", 0, 0, 0x6D);
    key("plus.on.leaf", 0, 0, 0x6B);
    key("multiply.on.leaf", 0, 0, 0x6A);
    key("left.closed.child", 0, 0, 0x25);
    key("shift.up", 1, 0, 0x26);
    key("ctrl.home", 0, 1, 0x24);
    key("tab", 0, 0, 0x09);
    key("f2", 0, 0, 0x71);
    key("delete.key", 0, 0, 0x2E);
    DestroyWindow(tree);
}

/* 子を持つと申告しながら子の無い項目。 */
static void declared(HWND parent) {
    HANDLE item;
    logging = FALSE;
    tree = CreateWindowExA(0, "SysTreeView32", "", WS_CHILD | 0x0007u, 0, 0, 200, 100, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    item = insert((HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0000u, (HANDLE)(__INTPTR_TYPE__)(int)0xFFFF0002u, "hollow", 12, TVIF_CHILDREN, 1);
    logging = TRUE;
    send("expand.hollow", TVM_EXPAND, 2, (LPARAM)item);
    send("expand.hollow.again", TVM_EXPAND, 2, (LPARAM)item);
    send("select.hollow", TVM_SELECTITEM, 9, (LPARAM)item);
    key("right.hollow", 0, 0, 0x27);
    send("delete.hollow", TVM_DELETEITEM, 0, (LPARAM)item);
    DestroyWindow(tree);
}

IMPORT void WINAPI Sleep(DWORD milliseconds);

/* 打って探す時間切れ: 間を置いて次の字を打つ。 */
static void pauses(HWND parent) {
    static const DWORD waits[4] = {100, 600, 1100, 2100};
    int at;
    for (at = 0; at < 4; at++) {
        open(parent, 0x0007u, 200);
        logging = FALSE;
        SetFocus(tree);
        SendMessageA(tree, 0x0102u, 'b', 1);
        Sleep(waits[at]);
        put("wait:");
        field("ms", waits[at]);
        put("\r\n");
        SendMessageA(tree, 0x0102u, 'a', 1);
        searching("search");
        SetFocus(parent);
        DestroyWindow(tree);
    }
}

/* 投函した字は取り出した時刻を持つので、間を置くと探す文字列が始め直しになる。 */
static void pump(void) {
    MSG msg;
    while (PeekMessageA(&msg, NULL, 0, 0, 1)) {
        DispatchMessageA(&msg);
    }
}

static void posted(HWND parent) {
    static const DWORD waits[5] = {100, 700, 900, 1100, 2100};
    int at;
    for (at = 0; at < 5; at++) {
        open(parent, 0x0007u, 200);
        logging = FALSE;
        SetFocus(tree);
        pump();
        PostMessageA(tree, 0x0102u, 'b', 1);
        pump();
        Sleep(waits[at]);
        put("wait:");
        field("ms", waits[at]);
        put("\r\n");
        PostMessageA(tree, 0x0102u, 'a', 1);
        pump();
        searching("search");
        field("caret", number(next(9u, NULL)));
        put("\r\n");
        SetFocus(parent);
        DestroyWindow(tree);
    }
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_TREEVIEW_CLASSES};
    HINSTANCE module = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND parent;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("treeview: start\r\n");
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
    wc.class_name = "SakeTreeParent";
    RegisterClassA(&wc);
    parent = CreateWindowExA(0, "SakeTreeParent", "parent", 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    put("== messages\r\n");
    messages(parent, 0x0007u);
    put("== messages.showsel\r\n");
    messages(parent, 0x0027u);
    put("== keys\r\n");
    keys(parent, 0x0007u);
    callbacks(parent);
    put("== layout\r\n");
    layout(parent, 0x0007u);
    put("== layout.plain\r\n");
    layout(parent, 0x0000u);
    put("== typing\r\n");
    typing(parent, 0x0007u);
    put("== edges\r\n");
    edges(parent);
    put("== declared\r\n");
    declared(parent);
    put("== pauses\r\n");
    pauses(parent);
    put("== posted\r\n");
    posted(parent);
    put("treeview: end\r\n");
    ExitProcess(42);
}
