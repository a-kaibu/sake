/*
 * Common-Controls 6 の manifest のあるプロセスで、TCS_BOTTOM の自分で描くタブを、CreateWindowExW とダイアログのテンプレート
 * (Notepad++ のドッキングの器) で作って問うゲスト。
 *
 * 作る間に親へ届くメッセージの番号、様式、位置、見出しの長方形 (TCM_GETITEMRECT) と中身の長方形 (TCM_ADJUSTRECT) を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef void *HWND;
typedef unsigned int UINT;
typedef __SIZE_TYPE__ WPARAM;
typedef __PTRDIFF_TYPE__ LPARAM;
typedef __PTRDIFF_TYPE__ LRESULT;
typedef LRESULT(__stdcall *WNDPROC)(HWND, UINT, WPARAM, LPARAM);

typedef struct {
    UINT style;
    WNDPROC proc;
    int class_extra;
    int window_extra;
    HANDLE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    const WCHAR *menu_name;
    const WCHAR *class_name;
} WNDCLASSW;

typedef struct {
    LONG left, top, right, bottom;
} RECT;

typedef struct {
    UINT mask;
    DWORD state;
    DWORD state_mask;
    WCHAR *text;
    int text_max;
    int image;
    LPARAM param;
} TCITEMW;

IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT HANDLE WINAPI ImageList_Create(int cx, int cy, UINT flags, int initial, int grow);
IMPORT unsigned short WINAPI RegisterClassW(const WNDCLASSW *wc);
IMPORT HWND WINAPI CreateWindowExW(DWORD ex, const WCHAR *cls, const WCHAR *title, DWORD style, int x, int y, int w, int h, HWND parent, HANDLE menu, HANDLE instance, void *param);
IMPORT LRESULT WINAPI SendMessageW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI DefWindowProcW(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI GetWindowLongW(HWND hwnd, int index);
IMPORT BOOL WINAPI IsWindowUnicode(HWND hwnd);
IMPORT HANDLE WINAPI GetModuleHandleW(const WCHAR *name);
IMPORT HANDLE WINAPI CreateFontW(int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline, DWORD strikeout, DWORD charset, DWORD out_precision, DWORD clip_precision, DWORD quality, DWORD pitch, const WCHAR *face);

#define WS_CHILD 0x40000000u
#define WS_POPUP 0x80000000u
#define GWL_STYLE (-16)
IMPORT LONG WINAPI SetWindowLongW(HWND hwnd, int index, LONG value);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT DWORD WINAPI GetLastError(void);
#define GWL_EXSTYLE (-20)
#define WM_SETFONT 0x0030u
#define TCM_GETITEMCOUNT 0x1304u
#define TCM_SETIMAGELIST 0x1303u
#define TCIF_IMAGE 2u
#define ILC_COLOR32 0x20u
#define TCM_GETITEMRECT 0x130Au
#define TCM_SETCURSEL 0x130Cu
#define TCM_ADJUSTRECT 0x1328u
#define TCM_SETITEMSIZE 0x1329u
#define TCM_SETPADDING 0x132Bu
#define TCM_GETROWCOUNT 0x132Cu
#define TCM_INSERTITEMW 0x133Eu
#define TCIF_TEXT 1u
#define MARK 1234u

/* Notepad++ のドッキングの器が使うタブの様式: WS_CHILD | TCS_OWNERDRAWFIXED | TCS_BOTTOM (0x0002)。 */
#define BOTTOM_STYLE 0x40002002u
#define WM_INITDIALOG 0x0110u
typedef LRESULT(__stdcall *DLGPROC)(HWND, UINT, WPARAM, LPARAM);
IMPORT HWND WINAPI CreateDialogIndirectParamW(HANDLE instance, const void *tmpl, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT int WINAPI MapWindowPoints(HWND from, HWND to, RECT *rect, UINT count);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);

#define TCM_SETMINTABWIDTH 0x1331u

static int logging;

static void number(const char *label, DWORD value) {
    put(label);
    put_hex(value);
}

static void rect_line(const char *label, const RECT *r) {
    number(label, (DWORD)r->left);
    number(",", (DWORD)r->top);
    number(",", (DWORD)r->right);
    number(",", (DWORD)r->bottom);
    put("\r\n");
}

static LRESULT __stdcall parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        number("parent msg=", msg);
        put("\r\n");
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

static LRESULT __stdcall dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)hwnd;
    (void)wparam;
    (void)lparam;
    /* WM_GETICON は他のプロセス (シェル) も送り、実機の回ごとに数が変わるので書かない。 */
    if (logging && msg != 0x007Fu) {
        number("dialog msg=", msg);
        put("\r\n");
    }
    return msg == WM_INITDIALOG;
}

/* 見出しの長方形と中身の長方形を書く。 */
static void rects(HWND tab, int count) {
    RECT r;
    int i;
    for (i = 0; i < count; i++) {
        r.left = r.top = r.right = r.bottom = -1;
        line("item", (DWORD)SendMessageW(tab, TCM_GETITEMRECT, (WPARAM)i, (LPARAM)&r));
        rect_line("  ", &r);
    }
    r.left = 0;
    r.top = 0;
    r.right = 200;
    r.bottom = 100;
    SendMessageW(tab, TCM_ADJUSTRECT, 0, (LPARAM)&r);
    rect_line("adjust smaller ", &r);
    r.left = 0;
    r.top = 0;
    r.right = 200;
    r.bottom = 100;
    SendMessageW(tab, TCM_ADJUSTRECT, 1, (LPARAM)&r);
    rect_line("adjust larger ", &r);
}

/* 見出し三つを足して長方形を書く。 */
static void filled(HWND tab, HANDLE font) {
    static WCHAR NAMES[3][12] = {{'n', 'e', 'w', ' ', '1', 0}, {'A', 'b', 0}, {'a', ' ', 'l', 'o', 'n', 'g', 'e', 'r', ' ', 'x', 0}};
    int i;
    line("rows", (DWORD)SendMessageW(tab, TCM_GETROWCOUNT, 0, 0));
    rects(tab, 0);
    SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
    for (i = 0; i < 3; i++) {
        TCITEMW item = {0};
        item.mask = TCIF_TEXT;
        item.text = NAMES[i];
        line("insert", (DWORD)SendMessageW(tab, TCM_INSERTITEMW, (WPARAM)i, (LPARAM)&item));
    }
    rects(tab, 3);
    line("minwidth", (DWORD)SendMessageW(tab, TCM_SETMINTABWIDTH, 0, 100));
    rects(tab, 3);
    line("minwidth again", (DWORD)SendMessageW(tab, TCM_SETMINTABWIDTH, 0, 10));
    rects(tab, 3);
    line("minwidth default", (DWORD)SendMessageW(tab, TCM_SETMINTABWIDTH, 0, -1));
    rects(tab, 3);
    line("setpadding", (DWORD)SendMessageW(tab, TCM_SETPADDING, 0, (12 << 16) | 9));
    line("setsize", (DWORD)SendMessageW(tab, TCM_SETITEMSIZE, 0, (25 << 16) | 60));
    rects(tab, 3);
    line("select", (DWORD)SendMessageW(tab, TCM_SETCURSEL, 2, 0));
    rects(tab, 3);
}

/* 書体と見出しより先に最小の幅を決め、後で書体を替えても残るかを書く。 */
static void narrowed_first(HWND tab, HANDLE font, HANDLE large) {
    static WCHAR NAMES[2][12] = {{'A', 'b', 0}, {'a', ' ', 'l', 'o', 'n', 'g', 'e', 'r', ' ', 'x', 0}};
    int i;
    line("minwidth first", (DWORD)SendMessageW(tab, TCM_SETMINTABWIDTH, 0, 20));
    SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
    for (i = 0; i < 2; i++) {
        TCITEMW item = {0};
        item.mask = TCIF_TEXT;
        item.text = NAMES[i];
        line("insert", (DWORD)SendMessageW(tab, TCM_INSERTITEMW, (WPARAM)i, (LPARAM)&item));
    }
    rects(tab, 2);
    SendMessageW(tab, WM_SETFONT, (WPARAM)large, 0);
    rects(tab, 2);
    line("minwidth after", (DWORD)SendMessageW(tab, TCM_SETMINTABWIDTH, 0, -1));
    rects(tab, 2);
}

/* 作ったタブの様式と長方形。 */
static void described(HWND tab, HWND parent) {
    RECT r = {0, 0, 0, 0};
    line("tab", (DWORD)(tab != NULL));
    line("style", (DWORD)GetWindowLongW(tab, GWL_STYLE));
    line("exstyle", (DWORD)GetWindowLongW(tab, GWL_EXSTYLE));
    GetWindowRect(tab, &r);
    MapWindowPoints(NULL, parent, &r, 2);
    rect_line("window ", &r);
}

/* DLGTEMPLATEEX でない形のテンプレート。子は SysTabControl32 一つ。 */
static unsigned int backing[64];

static const void *build(DWORD style) {
    static const unsigned short head[] = {0x0000, 0x80c8, 0, 0, 1, 10, 10, 160, 100, 0, 0, 0};
    static const unsigned short name[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    unsigned short *words = (unsigned short *)backing;
    int at = 0, i;
    for (i = 0; i < (int)(sizeof head / sizeof head[0]); i++) {
        words[at++] = head[i];
    }
    at += at & 1;
    words[at++] = (unsigned short)style;
    words[at++] = (unsigned short)(style >> 16);
    words[at++] = 0;
    words[at++] = 0;
    words[at++] = 4;
    words[at++] = 4;
    words[at++] = 140;
    words[at++] = 80;
    words[at++] = 0x41A;
    for (i = 0; i < (int)(sizeof name / sizeof name[0]); i++) {
        words[at++] = name[i];
    }
    words[at++] = 0;
    words[at] = 0;
    return backing;
}

static void templated(const char *label, DWORD style, HWND owner, HANDLE instance, HANDLE font) {
    HWND dialog, tab;
    put(label);
    put("\r\n");
    logging = 1;
    dialog = CreateDialogIndirectParamW(instance, build(style), owner, dialog_proc, 0);
    logging = 0;
    line("dialog", (DWORD)(dialog != NULL));
    tab = GetDlgItem(dialog, 0x41A);
    described(tab, dialog);
    line("focused", (DWORD)(GetFocus() == tab));
    filled(tab, font);
    DestroyWindow(dialog);
}

void entry(void) {
    static const WCHAR PARENT[] = {'S', 'a', 'k', 'e', 'B', 't', 'm', 0};
    static const WCHAR TAB[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    static const WCHAR EMPTY[] = {0};
    static const WCHAR FACE[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
    static const DWORD INIT[2] = {8, 0x8};
    WNDCLASSW wc = {0};
    HWND parent, tab;
    HANDLE font;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tabbottom: start\r\n");
    line("init", (DWORD)InitCommonControlsEx(INIT));
    font = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, FACE);
    wc.proc = parent_proc;
    wc.instance = GetModuleHandleW(NULL);
    wc.class_name = PARENT;
    line("class", (DWORD)(RegisterClassW(&wc) != 0));
    parent = CreateWindowExW(0, PARENT, EMPTY, WS_POPUP, 0, 0, 400, 300, NULL, NULL, wc.instance, NULL);
    put("created\r\n");
    logging = 1;
    tab = CreateWindowExW(0, TAB, EMPTY, BOTTOM_STYLE, 0, 0, 200, 100, parent, NULL, wc.instance, NULL);
    logging = 0;
    described(tab, parent);
    filled(tab, font);
    put("narrowed first\r\n");
    tab = CreateWindowExW(0, TAB, EMPTY, BOTTOM_STYLE, 0, 0, 200, 100, parent, NULL, wc.instance, NULL);
    narrowed_first(tab, font, CreateFontW(-20, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, FACE));
    templated("template bottom", BOTTOM_STYLE, parent, wc.instance, font);
    templated("template top", 0x40002000u, parent, wc.instance, font);
    templated("template plain", 0x50000000u, parent, wc.instance, font);
    put("tabbottom: end\r\n");
    ExitProcess(42);
}
