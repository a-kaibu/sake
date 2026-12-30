/*
 * ダイアログのテンプレートの SysListView32 (7-Zip の進み具合の窓の項目) を、DialogBoxIndirectParamW で作るゲスト。
 *
 * 項目の様式は 7-Zip 24.08 の 7zG.exe のダイアログ 97 の SysListView32 (WS_BORDER あり) と、WS_BORDER を除いたもの。
 * WM_INITDIALOG までに親が受けた知らせ、一覧のクラス・様式・位置・大きさ、隠して列と項目を足した答えを書く。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef unsigned short WCHAR;
typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT LRESULT WINAPI DialogBoxIndirectParamW(HINSTANCE instance, const void *tmpl, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *text, int max);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsWindowUnicode(HWND hwnd);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define WM_INITDIALOG 0x0110u
#define WM_NOTIFY 0x004Eu
#define WM_NOTIFYFORMAT 0x0055u
#define WM_PARENTNOTIFY 0x0210u
#define WM_SETFONT 0x0030u
#define WM_MEASUREITEM 0x002Cu
#define LVM_GETITEMCOUNT 0x1004u
#define LVM_GETITEMRECT 0x100Eu
#define LVM_SETEXTENDEDLISTVIEWSTYLE 0x1036u
#define LVS_EX_FULLROWSELECT 0x0020u
#define LVM_INSERTITEMW 0x104Du
#define LVM_INSERTCOLUMNW 0x1061u
#define LVM_GETCOLUMNWIDTH 0x101Du
#define LVM_GETHEADER 0x101Fu
#define LVM_GETSTRINGWIDTHW 0x1057u
#define HDN_ITEMCHANGINGW 0xFFFFFEC0u
#define HDN_ITEMCHANGEDW 0xFFFFFEBFu
#define LVM_SETCOLUMNWIDTH 0x101Eu
#define LVM_DELETEALLITEMS 0x1009u
#define LVM_GETITEMTEXTW 0x1073u
#define LVM_SETITEMTEXTW 0x1074u
#define LVM_GETUNICODEFORMAT 0x2006u
#define ICC_LISTVIEW_CLASSES 0x0001u
#define MARK 1234u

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
    int item;
    int button;
    const struct {
        UINT mask;
        int cxy;
    } *changed;
} HeaderNotify;

/* WM_NOTIFY の見出しの知らせを比べる一覧の見出しのウィンドウ。 */
static HWND heading_window;

typedef unsigned short WORD;

/* 組み立て中のテンプレートの語。 */
static WORD words[256];
static DWORD used;

static void word_(WORD value) {
    words[used++] = value;
}

static void dword_(DWORD value) {
    word_((WORD)value);
    word_((WORD)(value >> 16));
}

static void text_(const char *text) {
    while (*text) {
        word_((WORD)(unsigned char)*text++);
    }
    word_(0);
}

static void units_(int x, int y, int cx, int cy) {
    word_((WORD)x);
    word_((WORD)y);
    word_((WORD)cx);
    word_((WORD)cy);
}

#define DIALOG_STYLE 0x80cf08c0u

/* 一覧一つのダイアログのテンプレート。 */
static void build(DWORD list_style) {
    used = 0;
    dword_(DIALOG_STYLE);
    dword_(0);
    word_(1);
    units_(0, 0, 376, 188);
    word_(0);
    word_(0);
    text_("Sake list");
    word_(8);
    text_("SakeDlg Probe");
    if (used & 1) {
        word_(0);
    }
    dword_(list_style);
    dword_(0);
    units_(8, 124, 360, 48);
    word_(101);
    text_("SysListView32");
    text_("List1");
    word_(0);
}

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static void shape(const char *name, HWND hwnd, HWND list) {
    RECT whole, parent, client;
    char cls[32];
    GetWindowRect(list, &whole);
    GetWindowRect(hwnd, &parent);
    GetClientRect(list, &client);
    GetClassNameA(list, cls, sizeof cls);
    put(name);
    put(" class=");
    put(cls);
    field("style", (DWORD)GetWindowLongA(list, GWL_STYLE));
    field("ex", (DWORD)GetWindowLongA(list, GWL_EXSTYLE));
    field("width", (DWORD)(whole.right - whole.left));
    field("height", (DWORD)(whole.bottom - whole.top));
    field("client.right", (DWORD)client.right);
    field("client.bottom", (DWORD)client.bottom);
    field("visible", (DWORD)IsWindowVisible(list));
    field("unicode", (DWORD)IsWindowUnicode(list));
    put("\r\n");
}

/* 項目 0 と 1 の、項目全体 (LVIR_BOUNDS) と文字 (LVIR_LABEL) の長方形。 */
static void rects(const char *name, HWND list) {
    static const int parts[] = {0, 2};
    int row;
    int part;
    for (row = 0; row < 2; row++) {
        for (part = 0; part < 2; part++) {
            RECT rect = {parts[part], 0, 0, 0};
            DWORD answer = (DWORD)SendMessageW(list, LVM_GETITEMRECT, (WPARAM)row, (LPARAM)&rect);
            put(name);
            field("row", (DWORD)row);
            field("part", (DWORD)parts[part]);
            field("answer", answer);
            field("left", (DWORD)rect.left);
            field("top", (DWORD)rect.top);
            field("right", (DWORD)rect.right);
            field("bottom", (DWORD)rect.bottom);
            put("\r\n");
        }
    }
}

/* 副項目の番号を持つ列 (LVCF_WIDTH・LVCF_TEXT・LVCF_SUBITEM。7zG.exe の列の形) を足し、副項目の文字を往復させる。 */
static void column_with_subitem(HWND list) {
    static WCHAR heading[] = {'s', 'u', 'b', 0};
    static WCHAR two[] = {'t', 'w', 'o', 0};
    static WCHAR got[8];
    Column column = {0xE, 0x10002, 50, heading, 0, 1};
    Item item = {0, 0, 1, 0, 0, two, 0, 0, 0};
    line("  column.sub", (DWORD)SendMessageW(list, LVM_INSERTCOLUMNW, 1, (LPARAM)&column));
    line("  column.sub.width", (DWORD)SendMessageW(list, LVM_GETCOLUMNWIDTH, 1, 0));
    line("  column.sub.set", (DWORD)SendMessageW(list, LVM_SETITEMTEXTW, 0, (LPARAM)&item));
    item.text = got;
    item.text_max = 8;
    line("  column.sub.length", (DWORD)SendMessageW(list, LVM_GETITEMTEXTW, 0, (LPARAM)&item));
    line("  column.sub.first", (DWORD)got[0]);
    rects("  column.sub.rect", list);
}

/* 幅を変える 13 回を、二つのダイアログで測る。記録が違ったときだけ、最後に標準エラーへ書く。 */
typedef struct {
    DWORD before_set, after_set, before_get, after_get, final_error;
    DWORD answer, width;
} ResizeSample;

static ResizeSample resize_samples[2 * 13];
static DWORD resize_count;
static BOOL resize_differs;

/* 列の幅の指定 `width` (-1 は LVSCW_AUTOSIZE、-2 は LVSCW_AUTOSIZE_USEHEADER。7zG.exe は MAKELPARAM で下位の語に渡す)。 */
static void resize(const char *name, HWND list, WPARAM column, int width) {
    ResizeSample sample;
    SetLastError(MARK);
    put(name);
    sample.before_set = GetLastError();
    sample.answer = (DWORD)SendMessageW(list, LVM_SETCOLUMNWIDTH, column, (LPARAM)(DWORD)(WORD)width);
    sample.after_set = GetLastError();
    field("answer", sample.answer);
    sample.before_get = GetLastError();
    sample.width = (DWORD)SendMessageW(list, LVM_GETCOLUMNWIDTH, column, 0);
    sample.after_get = GetLastError();
    field("width", sample.width);
    sample.final_error = GetLastError();
    field("error", sample.final_error);
    put("\r\n");
    if (sample.final_error != MARK) {
        resize_differs = TRUE;
    }
    if (resize_count < sizeof resize_samples / sizeof resize_samples[0]) {
        resize_samples[resize_count++] = sample;
    }
}

static void describe_resize(void) {
    DWORD at;
    HANDLE saved;
    if (!resize_differs) {
        return;
    }
    saved = out;
    out = GetStdHandle(STD_ERROR_HANDLE);
    for (at = 0; at < resize_count; at++) {
        const ResizeSample *sample = &resize_samples[at];
        put("resize.diag");
        field("case", at);
        field("before.set", sample->before_set);
        field("after.set", sample->after_set);
        field("before.get", sample->before_get);
        field("after.get", sample->after_get);
        field("final", sample->final_error);
        field("answer", sample->answer);
        field("width", sample->width);
        put("\r\n");
    }
    out = saved;
}

static void column_widths(HWND list) {
    static WCHAR wide[] = {'W', 'W', 'W', 'W', 'W', 'W', 'W', 'W', 0};
    static WCHAR empty[] = {0};
    Item item = {0, 0, 0, 0, 0, wide, 0, 0, 0};
    static WCHAR name[] = {'n', 'a', 'm', 'e', 0};
    static WCHAR two[] = {'t', 'w', 'o', 0};
    static WCHAR one[] = {'o', 'n', 'e', 0};
    char cls[32];
    RECT header_rect, list_rect;
    heading_window = (HWND)SendMessageW(list, LVM_GETHEADER, 0, 0);
    GetClassNameA(heading_window, cls, sizeof cls);
    put("  header.window class=");
    put(cls);
    field("style", (DWORD)GetWindowLongA(heading_window, GWL_STYLE));
    field("ex", (DWORD)GetWindowLongA(heading_window, GWL_EXSTYLE));
    field("visible", (DWORD)IsWindowVisible(heading_window));
    field("parent.list", (DWORD)(GetParent(heading_window) == list));
    field("id", (DWORD)GetDlgCtrlID(heading_window));
    GetWindowRect(heading_window, &header_rect);
    GetWindowRect(list, &list_rect);
    field("left", (DWORD)(header_rect.left - list_rect.left));
    field("top", (DWORD)(header_rect.top - list_rect.top));
    field("width", (DWORD)(header_rect.right - header_rect.left));
    field("height", (DWORD)(header_rect.bottom - header_rect.top));
    put("\r\n");
    item.item = 1;
    item.subitem = 1;
    item.text = two;
    SendMessageW(list, LVM_SETITEMTEXTW, 1, (LPARAM)&item);
    item.subitem = 0;
    item.text = wide;
    item.item = 0;
    line("  string.name", (DWORD)SendMessageW(list, LVM_GETSTRINGWIDTHW, 0, (LPARAM)name));
    line("  string.one", (DWORD)SendMessageW(list, LVM_GETSTRINGWIDTHW, 0, (LPARAM)one));
    line("  string.two", (DWORD)SendMessageW(list, LVM_GETSTRINGWIDTHW, 0, (LPARAM)two));
    line("  string.wide", (DWORD)SendMessageW(list, LVM_GETSTRINGWIDTHW, 0, (LPARAM)wide));
    resize("  set", list, 0, 70);
    resize("  auto", list, 0, -1);
    resize("  auto.sub", list, 1, -1);
    resize("  header", list, 0, -2);
    resize("  header.sub", list, 1, -2);
    SendMessageW(list, LVM_SETITEMTEXTW, 1, (LPARAM)&item);
    resize("  auto.long", list, 0, -1);
    resize("  header.long", list, 0, -2);
    item.text = empty;
    SendMessageW(list, LVM_SETITEMTEXTW, 1, (LPARAM)&item);
    SendMessageW(list, LVM_SETITEMTEXTW, 0, (LPARAM)&item);
    resize("  auto.empty.text", list, 0, -1);
    line("  clear", (DWORD)SendMessageW(list, LVM_DELETEALLITEMS, 0, 0));
    resize("  auto.no.rows", list, 0, -1);
    resize("  auto.no.rows.sub", list, 1, -1);
    resize("  header.no.rows", list, 0, -2);
    resize("  header.no.rows.sub", list, 1, -2);
    resize("  set.zero", list, 0, 0);
    /* 無い列の LVM_GETCOLUMNWIDTH の答えは決まらない値なので、指定の答えだけを書く。 */
    SetLastError(MARK);
    line("  set.missing", (DWORD)SendMessageW(list, LVM_SETCOLUMNWIDTH, 5, 10));
    line("  set.missing.error", GetLastError());
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    static WCHAR name[] = {'n', 'a', 'm', 'e', 0};
    static WCHAR one[] = {'o', 'n', 'e', 0};
    Column column = {6, 0, 30, name, 0, 0};
    Item item = {1, 0, 0, 0, 0, one, 0, 0, 0};
    HWND list;
    (void)wparam;
    if (msg == WM_NOTIFYFORMAT || msg == WM_NOTIFY || msg == WM_PARENTNOTIFY || msg == WM_MEASUREITEM || msg == WM_SETFONT || msg == WM_INITDIALOG) {
        put("  message");
        field("msg", msg);
        if (msg == WM_NOTIFY) {
            field("code", ((Notify *)lparam)->code);
            if (((Notify *)lparam)->code == HDN_ITEMCHANGINGW || ((Notify *)lparam)->code == HDN_ITEMCHANGEDW) {
                const HeaderNotify *note = (const HeaderNotify *)lparam;
                field("from.header", (DWORD)(note->header.from == heading_window));
                field("id", note->header.id);
                field("item", (DWORD)note->item);
                field("button", (DWORD)note->button);
                field("mask", note->changed->mask);
                field("cxy", (DWORD)note->changed->cxy);
            }
        }
        put("\r\n");
    }
    if (msg != WM_INITDIALOG) {
        return FALSE;
    }
    list = GetDlgItem(hwnd, 101);
    shape("  made", hwnd, list);
    line("  unicode.format", (DWORD)SendMessageW(list, LVM_GETUNICODEFORMAT, 0, 0));
    line("  hide", (DWORD)ShowWindow(list, 0));
    shape("  hidden", hwnd, list);
    line("  column", (DWORD)SendMessageW(list, LVM_INSERTCOLUMNW, 0, (LPARAM)&column));
    line("  width", (DWORD)SendMessageW(list, LVM_GETCOLUMNWIDTH, 0, 0));
    line("  item", (DWORD)SendMessageW(list, LVM_INSERTITEMW, 0, (LPARAM)&item));
    line("  count", (DWORD)SendMessageW(list, LVM_GETITEMCOUNT, 0, 0));
    item.item = 1;
    line("  second", (DWORD)SendMessageW(list, LVM_INSERTITEMW, 0, (LPARAM)&item));
    rects("  rect", list);
    line("  extended", (DWORD)SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, LVS_EX_FULLROWSELECT));
    rects("  extended.rect", list);
    column_with_subitem(list);
    column_widths(list);
    EndDialog(hwnd, 7);
    return TRUE;
}

void entry(void) {
    DWORD fonts = 0;
    DWORD classes[2] = {8, ICC_LISTVIEW_CLASSES};
    static const DWORD styles[] = {0x5081c009u, 0x5001c009u};
    int at;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlglist: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    line("init", (DWORD)InitCommonControlsEx(classes));
    for (at = 0; at < 2; at++) {
        build(styles[at]);
        line("list.style", styles[at]);
        SetLastError(MARK);
        line("result", (DWORD)DialogBoxIndirectParamW(GetModuleHandleA(NULL), words, NULL, proc, 0));
    }
    put("dlglist: exit\r\n");
    describe_resize();
    ExitProcess(42);
}
