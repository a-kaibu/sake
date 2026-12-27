/*
 * CreateWindowExW で作る SysListView32 の列と項目の文字と、親へ送る知らせの形式を問うゲスト。
 *
 * 親は UNICODE のクラスで、WM_NOTIFYFORMAT には DefWindowProcW が答える。隠れた一覧に、W と A の両方で列と項目と文字を足して読み、
 * ANSI コードページ (1252) に無い文字と LPSTR_TEXTCALLBACK の項目を読み、W の手続きで差し替える。親が受けたメッセージと答えを書く。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;
typedef unsigned char BYTE;

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT ATOM WINAPI RegisterClassW(const void *wc);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, HMENU menu, HINSTANCE instance, void *param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT LONG WINAPI SetWindowLongW(HWND hwnd, int index, LONG value);
IMPORT LRESULT WINAPI CallWindowProcW(void *proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI IsWindowUnicode(HWND hwnd);

#define WM_NOTIFY 0x004Eu
#define WM_NOTIFYFORMAT 0x0055u
#define WS_CHILD 0x40000000u
#define GWL_WNDPROC (-4)
#define LVS_REPORT 0x0001u
#define LVS_SHAREIMAGELISTS 0x0040u
#define LVS_EDITLABELS 0x0200u
#define ICC_LISTVIEW_CLASSES 0x0001u

#define LVM_SETUNICODEFORMAT 0x2005u
#define LVM_GETUNICODEFORMAT 0x2006u
#define LVM_GETITEMCOUNT 0x1004u
#define LVM_GETITEMA 0x1005u
#define LVM_INSERTITEMA 0x1007u
#define LVM_INSERTCOLUMNA 0x101Bu
#define LVM_GETCOLUMNWIDTH 0x101Du
#define LVM_GETITEMTEXTA 0x102Du
#define LVM_SETITEMTEXTA 0x102Eu
#define LVM_GETITEMW 0x104Bu
#define LVM_SETITEMW 0x104Cu
#define LVM_INSERTITEMW 0x104Du
#define LVM_INSERTCOLUMNW 0x1061u
#define LVM_GETITEMTEXTW 0x1073u
#define LVM_SETITEMTEXTW 0x1074u

#define LVCF_FMT 1u
#define LVCF_WIDTH 2u
#define LVCF_TEXT 4u
#define LVIF_TEXT 1u
#define LVIF_PARAM 4u
#define CALLBACK_TEXT ((void *)-1)
#define LVN_GETDISPINFOA 0xFFFFFF6Au
#define LVN_GETDISPINFOW 0xFFFFFF4Fu

typedef struct {
    UINT mask;
    int format;
    int cx;
    const void *text;
    int text_max;
    int subitem;
} Column;

typedef struct {
    UINT mask;
    int item;
    int subitem;
    UINT state;
    UINT state_mask;
    void *text;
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
    Item item;
} DispInfo;

typedef struct {
    UINT style;
    LRESULT(CALLBACK *proc)(HWND, UINT, WPARAM, LPARAM);
    int class_extra;
    int window_extra;
    HINSTANCE instance;
    void *icon;
    void *cursor;
    void *background;
    const WCHAR *menu_name;
    const WCHAR *class_name;
} ClassW;

static HWND list;
static BOOL logging;
static void *original;
static DWORD seen;
/* 読む呼び出しに渡した入れ物。親に届く pszText がこれかを書く。 */
static void *given;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

/* NUL までの UTF-16 の単位を書く。 */
static void put_wide(const WCHAR *text) {
    int at;
    for (at = 0; at < 32 && text[at] != 0; at++) {
        field("u", text[at]);
    }
}

static void put_ansi(const char *text) {
    int at;
    for (at = 0; at < 32 && text[at] != 0; at++) {
        field("b", (BYTE)text[at]);
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && msg == WM_NOTIFYFORMAT) {
        put("  notifyformat");
        field("lparam", (DWORD)lparam);
        put("\r\n");
    }
    if (logging && msg == WM_NOTIFY) {
        DispInfo *info = (DispInfo *)lparam;
        put("  notify");
        field("code", info->header.code);
        if (info->header.code == LVN_GETDISPINFOW || info->header.code == LVN_GETDISPINFOA) {
            static WCHAR wide[] = {0x00E9, 0x65E5, 'z', 0};
            static char ansi[] = "\xe9z";
            field("item", (DWORD)info->item.item);
            field("param", (DWORD)info->item.param);
            field("subitem", (DWORD)info->item.subitem);
            field("max", (DWORD)info->item.text_max);
            field("own", (DWORD)(info->item.text == given));
            /* 利用者の値 66 の項目は、渡された入れ物に書く。他は自分の文字を指し返す。 */
            if (info->item.param == 66) {
                if (info->header.code == LVN_GETDISPINFOW) {
                    WCHAR *into = (WCHAR *)info->item.text;
                    into[0] = 0x00E9;
                    into[1] = 'w';
                    into[2] = 0;
                } else {
                    char *into = (char *)info->item.text;
                    into[0] = '\xe9';
                    into[1] = 'a';
                    into[2] = 0;
                }
            } else {
                info->item.text = info->header.code == LVN_GETDISPINFOW ? (void *)wide : (void *)ansi;
            }
        }
        put("\r\n");
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK subclassed(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    seen++;
    return CallWindowProcW(original, hwnd, msg, wparam, lparam);
}

static void call(const char *name, UINT message, WPARAM wparam, const void *lparam) {
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageW(list, message, wparam, (LPARAM)lparam));
}

/* 項目の副項目の文字を、W と A の両方で `room` の入れ物に読む。 */
static void texts(const char *name, int row, int sub, int room) {
    static WCHAR wide[32];
    static char ansi[32];
    Item item = {0, 0, 0, 0, 0, NULL, 0, 0, 0};
    int at;
    for (at = 0; at < 32; at++) {
        wide[at] = 0;
        ansi[at] = 0;
    }
    put(name);
    put(":\r\n");
    item.subitem = sub;
    item.text = wide;
    item.text_max = room;
    given = wide;
    line("  wide.length", (DWORD)SendMessageW(list, LVM_GETITEMTEXTW, (WPARAM)row, (LPARAM)&item));
    put("  wide");
    put_wide(wide);
    put("\r\n");
    item.text = ansi;
    item.text_max = room;
    given = ansi;
    line("  ansi.length", (DWORD)SendMessageW(list, LVM_GETITEMTEXTA, (WPARAM)row, (LPARAM)&item));
    put("  ansi");
    put_ansi(ansi);
    put("\r\n");
}

static void get(const char *name, UINT message, int row) {
    static BYTE buffer[64];
    Item item = {LVIF_TEXT | LVIF_PARAM, 0, 0, 0, 0, NULL, 32, 0, 0};
    int at;
    for (at = 0; at < 64; at++) {
        buffer[at] = 0;
    }
    item.item = row;
    item.text = buffer;
    given = buffer;
    call(name, message, 0, &item);
    line("  param", (DWORD)item.param);
    line("  own", (DWORD)(item.text == buffer));
    put("  text");
    if (message == LVM_GETITEMW) {
        put_wide((const WCHAR *)item.text);
    } else {
        put_ansi((const char *)item.text);
    }
    put("\r\n");
}

void entry(void) {
    static const DWORD init[2] = {8, ICC_LISTVIEW_CLASSES};
    static const WCHAR class_name[] = {'S', 'a', 'k', 'e', 'W', 0};
    static const WCHAR list_class[] = {'S', 'y', 's', 'L', 'i', 's', 't', 'V', 'i', 'e', 'w', '3', '2', 0};
    static const WCHAR empty[] = {0};
    static WCHAR name[] = {'N', 0x00E4, 'm', 'e', 0};
    static WCHAR first[] = {0x65E5, 0x672C, '.', 't', 'x', 't', 0};
    static WCHAR second[] = {'c', 'a', 'f', 0x00E9, ' ', 0x2013, 0};
    static WCHAR size[] = {'1', '2', ' ', 0x00B5, 0};
    static char third[] = "\x80 euro";
    HINSTANCE module = GetModuleHandleA(NULL);
    ClassW wc;
    HWND parent;
    Column column = {LVCF_FMT | LVCF_WIDTH | LVCF_TEXT, 0, 80, NULL, 0, 0};
    Item item = {LVIF_TEXT | LVIF_PARAM, 0, 0, 0, 0, NULL, 0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("listwide: start\r\n");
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
    wc.class_name = class_name;
    RegisterClassW(&wc);
    parent = CreateWindowExW(0, class_name, class_name, 0x00CF0000u, 0, 0, 300, 200, NULL, NULL, module, NULL);
    logging = TRUE;
    put("create:\r\n");
    list = CreateWindowExW(0, list_class, empty, WS_CHILD | LVS_REPORT | LVS_SHAREIMAGELISTS | LVS_EDITLABELS, 0, 0, 200, 100, parent, (HMENU)7, module, NULL);
    line("created", (DWORD)(list != NULL));
    line("unicode.window", (DWORD)IsWindowUnicode(list));
    call("unicode.format", LVM_GETUNICODEFORMAT, 0, NULL);
    column.text = name;
    call("column.wide", LVM_INSERTCOLUMNW, 0, &column);
    column.text = "Size";
    column.cx = 60;
    call("column.ansi", LVM_INSERTCOLUMNA, 1, &column);
    call("width.0", LVM_GETCOLUMNWIDTH, 0, NULL);
    item.text = first;
    item.param = 11;
    call("insert.wide", LVM_INSERTITEMW, 0, &item);
    item.item = 1;
    item.text = second;
    item.param = 22;
    call("insert.second", LVM_INSERTITEMW, 0, &item);
    item.item = 2;
    item.text = third;
    item.param = 33;
    call("insert.ansi", LVM_INSERTITEMA, 0, &item);
    item.item = 3;
    item.text = CALLBACK_TEXT;
    item.param = 44;
    call("insert.callback", LVM_INSERTITEMW, 0, &item);
    item.mask = LVIF_TEXT;
    item.item = 0;
    item.subitem = 1;
    item.text = size;
    call("subitem.wide", LVM_SETITEMTEXTW, 0, &item);
    item.text = third;
    call("subitem.ansi", LVM_SETITEMTEXTA, 1, &item);
    item.mask = LVIF_TEXT | LVIF_PARAM;
    item.item = 4;
    item.subitem = 0;
    item.text = CALLBACK_TEXT;
    item.param = 66;
    call("insert.writes", LVM_INSERTITEMW, 0, &item);
    texts("row.0", 0, 0, 32);
    texts("row.0.sub", 0, 1, 32);
    texts("row.0.short", 0, 0, 3);
    texts("row.0.one", 0, 0, 1);
    texts("row.1", 1, 0, 32);
    texts("row.1.sub", 1, 1, 32);
    texts("row.2", 2, 0, 32);
    texts("row.3", 3, 0, 32);
    texts("row.3.short", 3, 0, 2);
    texts("row.4", 4, 0, 32);
    get("get.wide", LVM_GETITEMW, 0);
    get("get.ansi", LVM_GETITEMA, 0);
    get("get.wide.callback", LVM_GETITEMW, 3);
    get("get.ansi.callback", LVM_GETITEMA, 3);
    get("get.wide.writes", LVM_GETITEMW, 4);
    get("get.ansi.writes", LVM_GETITEMA, 4);
    item.mask = LVIF_TEXT | LVIF_PARAM;
    item.item = 0;
    item.subitem = 0;
    item.text = second;
    item.param = 55;
    call("set.wide", LVM_SETITEMW, 0, &item);
    texts("row.0.set", 0, 0, 32);
    /* 知らせの形式を替えると、親に届く番号と文字の形が替わる。 */
    call("format.ansi", LVM_SETUNICODEFORMAT, 0, NULL);
    call("format.now", LVM_GETUNICODEFORMAT, 0, NULL);
    texts("row.3.asked.ansi", 3, 0, 32);
    texts("row.4.asked.ansi", 4, 0, 32);
    texts("row.3.short.asked.ansi", 3, 0, 2);
    texts("row.0.short.asked.ansi", 0, 0, 2);
    get("get.wide.asked.ansi", LVM_GETITEMW, 3);
    get("get.ansi.asked.ansi", LVM_GETITEMA, 3);
    get("get.wide.writes.asked.ansi", LVM_GETITEMW, 4);
    call("format.wide", LVM_SETUNICODEFORMAT, 1, NULL);
    call("format.wide.again", LVM_SETUNICODEFORMAT, 1, NULL);
    texts("row.3.three", 3, 0, 3);
    texts("row.3.four", 3, 0, 4);
    texts("row.3.one", 3, 0, 1);
    original = (void *)GetWindowLongW(list, GWL_WNDPROC);
    line("original", (DWORD)(original != NULL));
    line("subclass", (DWORD)((void *)SetWindowLongW(list, GWL_WNDPROC, (LONG)subclassed) == original));
    call("count.subclassed", LVM_GETITEMCOUNT, 0, NULL);
    texts("row.1.subclassed", 1, 0, 32);
    line("seen", seen);
    SetWindowLongW(list, GWL_WNDPROC, (LONG)original);
    logging = FALSE;
    line("destroy", (DWORD)DestroyWindow(list));
    put("listwide: end\r\n");
    ExitProcess(42);
}
