/*
 * Common-Controls 6 の manifest のあるプロセスで、CreateWindowExW で作る自分で描くタブ (Notepad++ の様式 0x4600A000) を問うゲスト。
 *
 * 親は UNICODE のクラスで、作る間と見出しを足す間に届くメッセージの番号を書く。様式、見出しの長方形 (TCM_GETITEMRECT)、
 * 中身の長方形 (TCM_ADJUSTRECT) を、TCM_SETITEMSIZE と TCM_SETPADDING の前後で書く。書体は Verdana。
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

/* 作るときに Notepad++ が渡す様式: WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN | TCS_OWNERDRAWFIXED | TCS_FOCUSNEVER。 */
#define TAB_STYLE 0x4600A000u

static int logging;

static void number(const char *label, DWORD value) {
    put(label);
    put_hex(value);
}

static LRESULT __stdcall parent_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        number("parent msg=", msg);
        put("\r\n");
    }
    return DefWindowProcW(hwnd, msg, wparam, lparam);
}

typedef struct {
    LONG height;
    LONG ascent;
    LONG descent;
    LONG internal;
    LONG external;
    LONG average;
    LONG rest[9];
} METRICS;

IMPORT void *WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, void *dc);
IMPORT HANDLE WINAPI SelectObject(void *dc, HANDLE object);
IMPORT BOOL WINAPI GetTextMetricsW(void *dc, METRICS *metrics);
IMPORT BOOL WINAPI GetTextExtentPoint32W(void *dc, const WCHAR *text, int count, LONG *size);

/* 書体の高さ、平均の幅と、見出しの文字の幅。 */
static void measure(HANDLE font, const WCHAR *text, int count) {
    METRICS metrics = {0};
    LONG size[2] = {0, 0};
    void *dc = GetDC(NULL);
    HANDLE old = SelectObject(dc, font);
    GetTextMetricsW(dc, &metrics);
    GetTextExtentPoint32W(dc, text, count, size);
    SelectObject(dc, old);
    ReleaseDC(NULL, dc);
    number("height=", (DWORD)metrics.height);
    number(" average=", (DWORD)metrics.average);
    number(" text=", (DWORD)size[0]);
    put("\r\n");
}

static void rects(const char *label, HWND tab, int count) {
    RECT r;
    int i;
    for (i = 0; i < count; i++) {
        r.left = r.top = r.right = r.bottom = -1;
        number(label, (DWORD)SendMessageW(tab, TCM_GETITEMRECT, (WPARAM)i, (LPARAM)&r));
        number(" ", (DWORD)r.left);
        number(",", (DWORD)r.top);
        number(",", (DWORD)r.right);
        number(",", (DWORD)r.bottom);
        put("\r\n");
    }
    r.left = 0;
    r.top = 0;
    r.right = 200;
    r.bottom = 100;
    SendMessageW(tab, TCM_ADJUSTRECT, 0, (LPARAM)&r);
    number("adjust ", (DWORD)r.left);
    number(",", (DWORD)r.top);
    number(",", (DWORD)r.right);
    number(",", (DWORD)r.bottom);
    put("\r\n");
}

/* 見出し "Ab" と長い見出しのタブを作り、余白 (幅・高さ)、書体の高さ、画像の一覧を替えて見出しを書く。 */
static void shape(const char *label, HWND parent, HANDLE instance, int height, DWORD padding, int image, LONG added) {
    static const WCHAR TAB[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    static const WCHAR EMPTY[] = {0};
    static const WCHAR FACE[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
    static WCHAR NAMES[3][16] = {{'A', 'b', 0}, {'a', ' ', 'l', 'o', 'n', 'g', 'e', 'r', ' ', 'x', 0}, {0}};
    HWND tab = CreateWindowExW(0, TAB, EMPTY, TAB_STYLE, 0, 0, 400, 100, parent, NULL, instance, NULL);
    int i;
    put(label);
    put("\r\n");
    if (added != 0) {
        SetWindowLongW(tab, GWL_STYLE, TAB_STYLE | added);
    }
    {
        HANDLE font = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, FACE);
        measure(font, NAMES[0], 2);
        measure(font, NAMES[1], 10);
        SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
    }
    if (padding != MARK) {
        SendMessageW(tab, TCM_SETPADDING, 0, (LPARAM)padding);
    }
    if (image != 0) {
        HANDLE list = ImageList_Create(image, image, ILC_COLOR32, 1, 1);
        line("setlist", (DWORD)SendMessageW(tab, TCM_SETIMAGELIST, 0, (LPARAM)list));
    }
    for (i = 0; i < 3; i++) {
        TCITEMW item = {0};
        item.mask = TCIF_TEXT | TCIF_IMAGE;
        item.text = NAMES[i];
        item.image = image != 0 && i != 2 ? 0 : -1;
        SendMessageW(tab, TCM_INSERTITEMW, (WPARAM)i, (LPARAM)&item);
    }
    rects("shaped", tab, 3);
}

/* 余白を見出しの後に替え、書体と画像の一覧と大きさの置き直しで寸法が変わるかを書く。 */
static void order(HWND parent, HANDLE instance, LONG added) {
    static const WCHAR TAB[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    static const WCHAR EMPTY[] = {0};
    static const WCHAR FACE[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
    static WCHAR NAMES[2][16] = {{'A', 'b', 0}, {0}};
    HWND tab = CreateWindowExW(0, TAB, EMPTY, TAB_STYLE, 0, 0, 400, 100, parent, NULL, instance, NULL);
    HANDLE font = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, FACE);
    int i;
    put("order\r\n");
    SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
    for (i = 0; i < 2; i++) {
        TCITEMW item = {0};
        item.mask = TCIF_TEXT;
        item.text = NAMES[i];
        SendMessageW(tab, TCM_INSERTITEMW, (WPARAM)i, (LPARAM)&item);
    }
    if (added != 0) {
        SetWindowLongW(tab, GWL_STYLE, TAB_STYLE | added);
        rects("restyled-late", tab, 2);
    }
    SendMessageW(tab, TCM_SETPADDING, 0, (6 << 16) | 12);
    rects("padded-late", tab, 2);
    SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
    rects("font-again", tab, 2);
    line("setsize", (DWORD)SendMessageW(tab, TCM_SETITEMSIZE, 0, (22 << 16) | 80));
    rects("size80", tab, 2);
    line("setsize", (DWORD)SendMessageW(tab, TCM_SETITEMSIZE, 0, (22 << 16) | 20));
    rects("size20", tab, 2);
    line("setsize", (DWORD)SendMessageW(tab, TCM_SETITEMSIZE, 0, (22 << 16) | 0));
    rects("size0", tab, 2);
}

/* 書体ごとの、何も書かない見出しの幅と高さと、英字の並びと数字と x の幅。 */
static void narrowest(HWND parent, HANDLE instance, const WCHAR *face, int height) {
    static const WCHAR TAB[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    static const WCHAR EMPTY[] = {0};
    static const WCHAR LETTERS[] = {'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', 'A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'I', 'J', 'K', 'L', 'M', 'N', 'O', 'P', 'Q', 'R', 'S', 'T', 'U', 'V', 'W', 'X', 'Y', 'Z', 0};
    static const WCHAR DIGIT[] = {'0', 0};
    HWND tab = CreateWindowExW(0, TAB, EMPTY, TAB_STYLE, 0, 0, 400, 100, parent, NULL, instance, NULL);
    HANDLE font = CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face);
    TCITEMW item = {0};
    item.mask = TCIF_TEXT;
    item.text = (WCHAR *)EMPTY;
    number("font ", (DWORD)-height);
    put("\r\n");
    measure(font, LETTERS, 52);
    measure(font, DIGIT, 1);
    SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
    SendMessageW(tab, TCM_INSERTITEMW, 0, (LPARAM)&item);
    rects("narrow", tab, 1);
}

/* 無い見出し index の長方形。答えと、書いたかを見る。 */
static void absent(const char *label, HWND tab, int index) {
    RECT r = {11, 22, 33, 44};
    line(label, (DWORD)SendMessageW(tab, TCM_GETITEMRECT, (WPARAM)index, (LPARAM)&r));
    number("  left", (DWORD)r.left);
    number("  top", (DWORD)r.top);
    number("  right", (DWORD)r.right);
    number("  bottom", (DWORD)r.bottom);
}

static void adjusted(HWND tab) {
    RECT r = {0, 0, 200, 100};
    line("  adjust", (DWORD)SendMessageW(tab, TCM_ADJUSTRECT, 0, (LPARAM)&r));
    number("  left", (DWORD)r.left);
    number("  top", (DWORD)r.top);
    number("  right", (DWORD)r.right);
    number("  bottom", (DWORD)r.bottom);
}

/* 見出しの無いタブの行の数と、長方形。 */
static void vacant(const char *label, HWND parent, HANDLE instance, DWORD style, HANDLE font) {
    static const WCHAR TAB[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    static const WCHAR EMPTY[] = {0};
    HWND tab = CreateWindowExW(0, TAB, EMPTY, style, 0, 0, 200, 100, parent, NULL, instance, NULL);
    line(label, (DWORD)SendMessageW(tab, TCM_GETROWCOUNT, 0, 0));
    /* 見出しの長方形は、自分で描くタブだけを問う。 */
    if (style & 0x2000u) {
        SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
        absent("  item", tab, 0);
        SendMessageW(tab, TCM_SETITEMSIZE, 0, (25 << 16) | 60);
        SendMessageW(tab, TCM_SETPADDING, 0, (12 << 16) | 9);
        absent("  sized item", tab, 0);
    }
    adjusted(tab);
}

/* 隠れた親の中のタブに、後からクラスの様式 TCS_BUTTONS (0x100) を足す。 */
static void restyled(HWND parent, HANDLE instance, HANDLE font) {
    static const WCHAR TAB[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    static const WCHAR EMPTY[] = {0};
    static WCHAR NAMES[2][12] = {{'A', 'b', 0}, {'a', ' ', 'l', 'o', 'n', 'g', 'e', 'r', ' ', 'x', 0}};
    HWND tab = CreateWindowExW(0, TAB, EMPTY, TAB_STYLE, 0, 0, 200, 100, parent, NULL, instance, NULL);
    LONG old;
    int i;
    put("restyled\r\n");
    SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
    SetLastError(0x4d2);
    old = SetWindowLongW(tab, GWL_STYLE, GetWindowLongW(tab, GWL_STYLE) | 0x100);
    line("error", GetLastError());
    line("old", (DWORD)old);
    line("style", (DWORD)GetWindowLongW(tab, GWL_STYLE));
    for (i = 0; i < 2; i++) {
        TCITEMW item = {0};
        item.mask = TCIF_TEXT;
        item.text = NAMES[i];
        line("insert", (DWORD)SendMessageW(tab, TCM_INSERTITEMW, (WPARAM)i, (LPARAM)&item));
    }
    line("rows", (DWORD)SendMessageW(tab, TCM_GETROWCOUNT, 0, 0));
    rects("buttons", tab, 2);
    absent("past end", tab, 2);
}

void entry(void) {
    static const WCHAR PARENT[] = {'S', 'a', 'k', 'e', 'O', 'w', 'n', 0};
    static const WCHAR TAB[] = {'S', 'y', 's', 'T', 'a', 'b', 'C', 'o', 'n', 't', 'r', 'o', 'l', '3', '2', 0};
    static const WCHAR EMPTY[] = {0};
    static const WCHAR FACE[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
    static WCHAR NAMES[3][12] = {{'n', 'e', 'w', ' ', '1', 0}, {'A', 'b', 0}, {'a', ' ', 'l', 'o', 'n', 'g', 'e', 'r', ' ', 'x', 0}};
    static const DWORD INIT[2] = {8, 0x8};
    WNDCLASSW wc = {0};
    HWND parent, tab;
    HANDLE font;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tabown: start\r\n");
    line("init", (DWORD)InitCommonControlsEx(INIT));
    font = CreateFontW(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, FACE);
    wc.proc = parent_proc;
    wc.instance = GetModuleHandleW(NULL);
    wc.class_name = PARENT;
    line("class", (DWORD)(RegisterClassW(&wc) != 0));
    parent = CreateWindowExW(0, PARENT, EMPTY, WS_POPUP, 0, 0, 200, 100, NULL, NULL, wc.instance, NULL);
    logging = 1;
    tab = CreateWindowExW(0, TAB, EMPTY, TAB_STYLE, 0, 0, 200, 100, parent, NULL, wc.instance, NULL);
    line("tab", (DWORD)(tab != NULL));
    line("unicode", (DWORD)IsWindowUnicode(tab));
    line("style", (DWORD)GetWindowLongW(tab, GWL_STYLE));
    line("exstyle", (DWORD)GetWindowLongW(tab, GWL_EXSTYLE));
    SendMessageW(tab, WM_SETFONT, (WPARAM)font, 0);
    for (i = 0; i < 3; i++) {
        TCITEMW item = {0};
        item.mask = TCIF_TEXT;
        item.text = NAMES[i];
        line("insert", (DWORD)SendMessageW(tab, TCM_INSERTITEMW, (WPARAM)i, (LPARAM)&item));
    }
    line("count", (DWORD)SendMessageW(tab, TCM_GETITEMCOUNT, 0, 0));
    absent("past end", tab, 3);
    absent("negative", tab, -1);
    line("rows", (DWORD)SendMessageW(tab, TCM_GETROWCOUNT, 0, 0));
    rects("item", tab, 3);
    line("setsize", (DWORD)SendMessageW(tab, TCM_SETITEMSIZE, 0, 25 << 16));
    rects("sized", tab, 3);
    line("setpadding", (DWORD)SendMessageW(tab, TCM_SETPADDING, 0, (12 << 16) | 9));
    line("setsize2", (DWORD)SendMessageW(tab, TCM_SETITEMSIZE, 0, (25 << 16) | 60));
    rects("padded", tab, 3);
    line("select", (DWORD)SendMessageW(tab, TCM_SETCURSEL, 2, 0));
    rects("chosen", tab, 3);
    logging = 0;
    shape("small", parent, wc.instance, -12, MARK, 0, 0);
    shape("large", parent, wc.instance, -20, MARK, 0, 0);
    shape("pad0", parent, wc.instance, -12, 0, 0, 0);
    shape("pad1", parent, wc.instance, -12, (1 << 16) | 1, 0, 0);
    shape("pad20", parent, wc.instance, -12, (5 << 16) | 20, 0, 0);
    shape("image16", parent, wc.instance, -12, MARK, 16, 0);
    shape("image32", parent, wc.instance, -12, MARK, 32, 0);
    shape("image16pad20", parent, wc.instance, -20, (5 << 16) | 20, 16, 0);
    shape("buttons", parent, wc.instance, -12, MARK, 0, 0x100);
    shape("buttons large", parent, wc.instance, -20, MARK, 0, 0x100);
    shape("buttons pad0", parent, wc.instance, -12, 0, 0, 0x100);
    shape("buttons pad20", parent, wc.instance, -12, (5 << 16) | 20, 0, 0x100);
    shape("buttons image16", parent, wc.instance, -12, MARK, 16, 0x100);
    shape("buttons image32", parent, wc.instance, -12, MARK, 32, 0x100);
    order(parent, wc.instance, 0);
    order(parent, wc.instance, 0x100);
    {
        static const WCHAR VERDANA[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
        static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
        int size;
        for (size = 8; size <= 32; size += 3) {
            narrowest(parent, wc.instance, VERDANA, -size);
            narrowest(parent, wc.instance, SEGOE, -size);
        }
    }
    restyled(parent, wc.instance, font);
    vacant("vacant", parent, wc.instance, TAB_STYLE, font);
    vacant("vacant buttons", parent, wc.instance, TAB_STYLE | 0x100u, font);
    vacant("vacant plain", parent, wc.instance, 0x40000000u, font);
    put("tabown: end\r\n");
    ExitProcess(42);
}
