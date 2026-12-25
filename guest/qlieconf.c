/*
 * 隠れたフォームの中に、システムのクラスを引き継いだタブとコンボボックスと、ゲストのクラスの入れ物を作る縦断シナリオ。体験版 b502b06fe9f1
 * (QLIE、Delphi の TPageControl・TTabSheet・TGroupBox・TComboBox) は、設定のフォームを隠したまま、この順に部品を作って値を置く。
 *
 * - フォーム (様式 0x06C80000) の子に、GetClassInfoA("SysTabControl32") の手続きを替えたクラスのタブ (0x46010000) を作り、番号を
 *   SetWindowLongA(GWL_ID) でハンドルに替え、フォントを置く。
 * - 大きさ 0 の入れ物 (WS_EX_CONTROLPARENT、0x46000000) をタブの子に、その子に枠、その子に "ComboBox" を引き継いだコンボボックス
 *   (0x44210243) を作り、文字列を足して選ぶ。
 * - タブの見出しを足し、置き直し、選び、TCM_ADJUSTRECT の場所へ入れ物を動かす。
 *
 * どの手続きに届くメッセージも深さをつけて書く。フォントで変わる高さは、フォントの tmHeight との差で書く。
 */
#include "winlog.h"
#include "gdi.h"
#include "paint.h"

typedef struct {
    LONG height;
    LONG ascent;
    LONG rest[12];
    BYTE tail[16];
} METRICS;

typedef struct {
    UINT mask;
    DWORD state;
    DWORD state_mask;
    char *text;
    int text_max;
    int image;
    LPARAM param;
} TCITEM;

IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *wc);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT ATOM WINAPI GlobalAddAtomA(LPCSTR name);
IMPORT ATOM WINAPI GlobalDeleteAtom(ATOM atom);
IMPORT HANDLE WINAPI GetPropA(HWND hwnd, LPCSTR name);
IMPORT BOOL WINAPI RedrawWindow(HWND hwnd, const RECT *rect, HANDLE region, UINT flags);
IMPORT BOOL WINAPI ScreenToClient(HWND hwnd, POINT *point);
IMPORT BOOL WINAPI InitCommonControlsEx(const DWORD *init);
IMPORT HGDIOBJ WINAPI CreateFontA(int h, int w, int esc, int orient, int weight, DWORD italic, DWORD underline, DWORD strike, DWORD charset, DWORD outprec, DWORD clipprec, DWORD quality, DWORD pitch, const char *face);
IMPORT BOOL WINAPI GetTextMetricsA(HDC dc, METRICS *metrics);

#define WM_NOTIFYFORMAT 0x0055u
#define WM_SETTEXT 0x000Cu
#define WM_SETREDRAW 0x000Bu
#define WM_SETFONT 0x0030u
#define WM_GETFONT 0x0031u

static HWND form;
static HWND tabs;
static HWND sheet;
static HWND group;
static HWND combo;
/* 子の作成で親に届く WM_NOTIFYFORMAT は、wParam が送り主のハンドル。 */
static LRESULT CALLBACK holder_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (msg != WM_NOTIFYFORMAT || !logging) {
        return naming_proc(hwnd, msg, wparam, lparam);
    }
    indent();
    put_window("proc", hwnd);
    put_value(" msg", msg);
    put_window(" window", (HWND)wparam);
    put_value(" lparam", (DWORD)lparam);
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

static WNDPROC tab_base;
static WNDPROC combo_base;
static HGDIOBJ font;

static LRESULT control(WNDPROC base, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    name_first(hwnd);
    if (!logging || from_mouse(msg) || msg >= 0xC000u || msg == WM_GETOBJECT) {
        return CallWindowProcA(base, hwnd, msg, wparam, lparam);
    }
    if (msg == WM_SETTEXT || msg == WM_GETTEXT || msg == WM_SETFONT || (msg >= 0x0140u && msg != WM_PARENTNOTIFY)) {
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put("\r\n");
        depth++;
    } else {
        enter(hwnd, msg, wparam, lparam);
    }
    result = CallWindowProcA(base, hwnd, msg, wparam, lparam);
    /* コンボボックスの WM_CREATE の答えは、実行ごとに変わる番地。 */
    leave(hwnd, msg, lparam, msg == WM_CREATE ? result != 0 : result);
    return result;
}

static LRESULT CALLBACK tab_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return control(tab_base, hwnd, msg, wparam, lparam);
}

/* 開く一覧の知らせでは、VCL の FindControl の問い (グローバルのアトムの GetPropA) も書く。 */
static LRESULT CALLBACK combo_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_PARENTNOTIFY && logging) {
        ATOM atom = GlobalAddAtomA("SakeQlieControl");
        SetLastError(MARK);
        indent();
        put_value("list.prop", (DWORD)GetPropA((HWND)lparam, (LPCSTR)(DWORD)atom));
        put_value(" error", GetLastError());
        put("\r\n");
        SetLastError(0);
        GlobalDeleteAtom(atom);
    }
    return control(combo_base, hwnd, msg, wparam, lparam);
}

static HWND make(int slot, const char *name, const char *class_name, const char *title, DWORD ex, DWORD style, int x, int y, int cx, int cy, HWND parent) {
    HWND made;
    call_begin(name);
    name_next(slot, name);
    made = CreateWindowExA(ex, class_name, title, style, x, y, cx, cy, parent, NULL, GetModuleHandleA(NULL), NULL);
    call_end(name, made != NULL);
    return made;
}

static LONG text_height(void) {
    METRICS metrics;
    HDC dc = GetDC(NULL);
    HGDIOBJ old = SelectObject(dc, font);
    GetTextMetricsA(dc, &metrics);
    SelectObject(dc, old);
    ReleaseDC(NULL, dc);
    return metrics.height;
}

/* 親のクライアントの座標の長方形と、フォントの高さを引いた高さ。 */
static void place(const char *name, HWND hwnd, HWND parent) {
    RECT rect;
    GetWindowRect(hwnd, &rect);
    ScreenToClient(parent, (POINT *)&rect.left);
    ScreenToClient(parent, (POINT *)&rect.right);
    indent();
    put(name);
    put_rect(" rect", &rect);
    GetClientRect(hwnd, &rect);
    put_rect(" client", &rect);
    put_value(" beyond", (DWORD)(rect.bottom - rect.top - text_height()));
    put("\r\n");
}

/* Delphi の TWinControl.CreateWnd と CreateHandle の後始末。 */
static void adopt(HWND hwnd) {
    call_begin("id");
    call_end("id", (DWORD)SetWindowLongA(hwnd, GWL_ID, (LONG)hwnd));
    put_value("id.same", GetWindowLongA(hwnd, GWL_ID) == (LONG)hwnd);
    put("\r\n");
    call_begin("front");
    call_end("front", (DWORD)SetWindowPos(hwnd, NULL, 0, 0, 0, 0, 0x13));
}

static DWORD send(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD answer;
    call_begin(name);
    answer = (DWORD)SendMessageA(hwnd, msg, wparam, lparam);
    call_end(name, answer);
    return answer;
}

/* 最後のエラーが実行ごとに 0 か元の値になるもの (フォントの寸法を初めて測るもの) を送る。エラーは書かない。 */
static DWORD send_measuring(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD answer;
    call_begin(name);
    hide_errors = 1;
    answer = (DWORD)SendMessageA(hwnd, msg, wparam, lparam);
    hide_errors = 0;
    SetLastError(MARK);
    call_end(name, answer);
    return answer;
}

static void whole(const char *name, HWND hwnd) {
    call_begin(name);
    call_end(name, (DWORD)InvalidateRect(hwnd, NULL, -1));
    call_begin("update");
    call_end("update", (DWORD)UpdateWindow(hwnd));
}

static WNDPROC derive(const char *base, const char *name, WNDPROC proc) {
    WNDCLASSA wc;
    WNDPROC inherited;
    HINSTANCE module = GetModuleHandleA(NULL);
    SetLastError(MARK);
    put_value("info.module", GetClassInfoA(module, base, &wc) != 0);
    put_value(" error", GetLastError());
    put_value(" instance", wc.instance == module);
    put("\r\n");
    inherited = wc.proc;
    wc.proc = proc;
    wc.instance = module;
    wc.class_name = name;
    wc.style = (wc.style & (base[0] == 'S' ? ~3u : ~0u)) & ~0x4080u;
    wc.style |= 8u;
    wc.background = NULL;
    put_value("registered", RegisterClassA(&wc) != 0);
    put("\r\n");
    return inherited;
}

static void container(const char *name) {
    WNDCLASSA wc;
    wc.style = 8;
    wc.proc = holder_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = name;
    put_value("registered", RegisterClassA(&wc) != 0);
    put("\r\n");
}

static void tab(int at, const char *text) {
    TCITEM item;
    TCITEM read;
    char buffer[8];
    unsigned i;
    item.mask = 3;
    item.state = 0;
    item.state_mask = 0;
    item.text = (char *)text;
    item.text_max = (int)length(text) + 1;
    item.image = at + 2;
    item.param = 0x5555;
    send_measuring("insert", tabs, 0x1307, (WPARAM)at, (LPARAM)&item);
    send_measuring("size", tabs, WM_SIZE, 0, 0x1A901B7);
    call_begin("redraw");
    call_end("redraw", (DWORD)RedrawWindow(tabs, NULL, NULL, 5));
    item.mask = 8;
    item.param = at + 100;
    send("set", tabs, 0x1306, (WPARAM)at, (LPARAM)&item);
    send("selected", tabs, 0x130B, 0, 0);
    for (i = 0; i < sizeof read; i++) {
        ((BYTE *)&read)[i] = 0xEE;
    }
    for (i = 0; i < sizeof buffer; i++) {
        buffer[i] = 0x55;
    }
    read.mask = 0xB;
    read.text = buffer;
    read.text_max = sizeof buffer;
    send("get", tabs, 0x1305, (WPARAM)at, (LPARAM)&read);
    put_value("item mask", read.mask);
    put_value(" state", read.state);
    put_value(" state_mask", read.state_mask);
    put_value(" text", read.text == buffer);
    put_value(" max", (DWORD)read.text_max);
    put_value(" image", (DWORD)read.image);
    put_value(" param", (DWORD)read.param);
    put_value(" low", ((DWORD *)buffer)[0]);
    put_value(" high", ((DWORD *)buffer)[1]);
    put("\r\n");
    read.mask = 8;
    read.param = 0;
    send("get.param", tabs, 0x1305, 0, (LPARAM)&read);
    put_value("param", (DWORD)read.param);
    put("\r\n");
    send("select", tabs, 0x130C, 0, 0);
}

static void combo_box(void) {
    combo = make(4, "combo", "TComboBox", NULL, 0, 0x44210243u, 24, 50, 201, 21, group);
    put_family("combo", combo);
    place("combo", combo, group);
    adopt(combo);
    send("combo.text", combo, WM_SETTEXT, 0, (LPARAM)"entry");
    send_measuring("combo.font", combo, WM_SETFONT, (WPARAM)font, 1);
    place("combo", combo, group);
    send("combo.limit", combo, 0x141, 0, 0);
    send("combo.count", combo, 0x146, 0, 0);
    send("combo.reflected", combo, 0xBE10, 0xA0001, 0x1000A);
    send("combo.still", combo, WM_SETREDRAW, 0, 0);
    send("combo.length", combo, WM_GETTEXTLENGTH, 0, 0);
    send("combo.reset", combo, 0x14B, 0, 0);
    call_begin("update");
    call_end("update", (DWORD)UpdateWindow(combo));
    send("combo.add", combo, 0x143, 0, (LPARAM)"zero");
    send("combo.add", combo, 0x143, 0, (LPARAM)"one");
    send("combo.add", combo, 0x143, 0, (LPARAM)"alpha");
    send("combo.moving", combo, WM_SETREDRAW, 1, 0);
    whole("combo.whole", combo);
    send("combo.count", combo, 0x146, 0, 0);
    send("combo.selected", combo, 0x147, 0, 0);
    send("combo.select", combo, 0x14E, 1, 0);
    send("combo.selected", combo, 0x147, 0, 0);
    send("combo.length", combo, WM_GETTEXTLENGTH, 0, 0);
    send("combo.select", combo, 0x14E, 9, 0);
    send("combo.selected", combo, 0x147, 0, 0);
    send("combo.select", combo, 0x14E, 0, 0);
    send("combo.select", combo, 0x14E, 0, 0);
    logging = 0;
    put_value("combo.font.same", (HGDIOBJ)SendMessageA(combo, WM_GETFONT, 0, 0) == font);
    put("\r\n");
    logging = 1;
    place("combo", combo, group);
}

void entry(void) {
    DWORD init[2] = {8, 8};
    RECT rect;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("qlieconf: start\r\n");
    font = CreateFontA(-13, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0, "MS Gothic");
    put_value("font", font != NULL);
    put("\r\n");
    container("TImoConfig");
    container("TTabSheet");
    container("TGroupBox");
    put_value("init", (DWORD)InitCommonControlsEx(init));
    put("\r\n");
    tab_base = derive("SysTabControl32", "TPageControl", tab_proc);
    combo_base = derive("COMBOBOX", "TComboBox", combo_proc);
    form = CreateWindowExA(0x10000, "TImoConfig", "form", 0x06C80000u, 100, 100, 460, 460, NULL, NULL, GetModuleHandleA(NULL), NULL);
    watch(0, form, "form");
    logging = 1;

    tabs = make(1, "tabs", "TPageControl", NULL, 0, 0x46010000u, 0, 0, 439, 425, form);
    put_family("tabs", tabs);
    adopt(tabs);
    call_begin("redraw");
    call_end("redraw", (DWORD)RedrawWindow(tabs, NULL, NULL, 5));
    send("tabs.font", tabs, WM_SETFONT, (WPARAM)font, 1);
    send("select.empty", tabs, 0x130C, 0, 0);
    send("selected.empty", tabs, 0x130B, 0, 0);
    send("tabs.reflected", tabs, 0xBE10, 0xA0001, 0x1000A);

    sheet = make(2, "sheet", "TTabSheet", "sheet", 0x10000, 0x46000000u, 0, 0, 0, 0, tabs);
    put_family("sheet", sheet);
    adopt(sheet);
    group = make(3, "group", "TGroupBox", "group", 0x10000, 0x46000000u, 8, 232, 417, 81, sheet);
    put_family("group", group);
    whole("group.whole", group);
    adopt(group);
    combo_box();

    tab(0, "Zero");
    tab(1, "Second page");
    tab(2, "");
    call_begin("bottom");
    call_end("bottom", (DWORD)SetWindowPos(sheet, (HWND)1, 0, 0, 0, 0, 3));
    rect.left = 0;
    rect.top = 0;
    rect.right = 439;
    rect.bottom = 425;
    send("adjust", tabs, 0x1328, 0, (LPARAM)&rect);
    put_four("adjusted", rect.left, rect.top - text_height(), rect.right, rect.bottom);
    put("\r\n");
    call_begin("move");
    call_end("move", (DWORD)SetWindowPos(sheet, NULL, 4, 25, 431, 396, 0x14));
    place("sheet", sheet, tabs);
    call_begin("move.same");
    call_end("move.same", (DWORD)SetWindowPos(sheet, NULL, 4, 25, 431, 396, 0x14));
    for (i = 0; i < 4; i++) {
        send("highlight", tabs, 0x1333, (WPARAM)i, 0);
    }
    send("select.last", tabs, 0x130C, 2, 0);
    send("selected", tabs, 0x130B, 0, 0);
    send("select.outside", tabs, 0x130C, 7, 0);
    send("selected", tabs, 0x130B, 0, 0);
    send("count", tabs, 0x1304, 0, 0);
    logging = 0;
    put("qlieconf: exit\r\n");
    ExitProcess(42);
}
