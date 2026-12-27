/*
 * SysTabControl32 (comctl32 5.82、テーマ無し) が、マウスのボタンとキーで何をするかを問うゲスト。
 *
 * タブに試験の書体 (guest/sakedlg.h) を渡して見出しを足し、マウスのメッセージを送って、親が受ける知らせ、タブ自身が受ける
 * メッセージ、後の選びとフォーカスと捕まえを書く。ボタンを離すメッセージは押す前に積んでおく。絵は描かない。
 */
#include "out.h"
#include "user.h"
#include "gdi.h"
#include "sakedlg.h"

IMPORT void WINAPI InitCommonControls(void);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic,
                                  DWORD underline, DWORD strikeout, DWORD charset, DWORD out_precision,
                                  DWORD clip_precision, DWORD quality, DWORD pitch, LPCSTR face);

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int command);
IMPORT BOOL WINAPI UpdateWindow(HWND hwnd);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetCapture(void);
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI SetKeyboardState(unsigned char *keys);
IMPORT BOOL WINAPI GetKeyboardState(unsigned char *keys);

#define WS_CHILD 0x40000000u
#define WS_VISIBLE 0x10000000u
#define TCM_GETCURSEL 0x130Bu
#define TCM_SETCURSEL 0x130Cu
#define TCM_HITTEST 0x130Du
#define TCM_GETITEMRECT 0x130Au
#define TCM_GETCURFOCUS 0x132Fu
#define TCM_INSERTITEMA 0x1307u
#define WM_SETFONT_ 0x0030u

typedef struct {
    UINT mask;
    DWORD state;
    DWORD state_mask;
    const char *text;
    int text_max;
    int image;
    LPARAM param;
} TCITEM;

typedef struct {
    POINT pt;
    UINT flags;
} TCHITTEST;

typedef struct {
    HWND from;
    UINT id;
    UINT code;
} Notify;

static HWND tab;
static BOOL logging;
static LRESULT veto;
static LONG inner;
static LRESULT veto_key;
static LRESULT veto_right;

static void field(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging) {
        if (msg == 0x004Eu) {
            const Notify *notify = (const Notify *)lparam;
            put("  notify");
            field("code", notify->code);
            field("id", notify->id);
            field("own", (DWORD)(notify->from == tab));
            field("cursel", (DWORD)SendMessageA(tab, TCM_GETCURSEL, 0, 0));
            /* TCN_KEYDOWN は詰めた NMTCKEYDOWN (仮想キーは 2 バイト)。 */
            if (notify->code == 0xFFFFFDDAu) {
                const unsigned short *keys = (const unsigned short *)(notify + 1);
                field("vk", keys[0]);
                field("flags", (DWORD)keys[1] | ((DWORD)keys[2] << 16));
            }
            put("\r\n");
            /* TCN_SELCHANGING。 */
            if (notify->code == 0xFFFFFDD8u) {
                return veto;
            }
            if (notify->code == 0xFFFFFDDAu) {
                return veto_key;
            }
            /* NM_RCLICK。 */
            if (notify->code == 0xFFFFFFFBu) {
                return veto_right;
            }
            return 0;
        } else if (msg == 0x0111u || msg == 0x007Bu || msg == 0x0210u || msg == 0x002Bu) {
            put("  msg");
            field("msg", msg);
            field("wparam", msg == 0x007Bu ? (DWORD)((HWND)wparam == tab) : wparam);
            put("\r\n");
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK watched(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging && (msg == 0x0007u || msg == 0x0008u || msg == 0x007Bu || msg == 0x0200u || msg == 0x0202u || msg == 0x0205u || msg == 0x0215u || msg == 0x000Fu)) {
        put("  tab");
        field("msg", msg);
        if (msg == 0x000Fu) {
            field("cursel", (DWORD)CallWindowProcA((void *)(size_t)inner, hwnd, TCM_GETCURSEL, 0, 0));
        }
        put("\r\n");
    }
    return CallWindowProcA((void *)(size_t)inner, hwnd, msg, wparam, lparam);
}

static LPARAM at(int x, int y) {
    return (LPARAM)(((DWORD)y << 16) | ((DWORD)x & 0xFFFFu));
}

static void state(void) {
    put("  state");
    field("cursel", (DWORD)SendMessageA(tab, TCM_GETCURSEL, 0, 0));
    field("curfocus", (DWORD)SendMessageA(tab, TCM_GETCURFOCUS, 0, 0));
    field("focus", (DWORD)(GetFocus() == tab));
    field("capture", (DWORD)(GetCapture() == tab));
    put("\r\n");
}

static void drain(void) {
    MSG msg;
    while (PeekMessageA(&msg, tab, 0x0100u, 0x0209u, PM_REMOVE)) {
        line("  left", msg.message);
    }
}

static void mouse(const char *name, UINT down, UINT up, int x, int y, WPARAM held) {
    static unsigned char keys[256];
    put(name);
    put(":\r\n");
    GetKeyboardState(keys);
    keys[0x10] = (held & 4u) != 0 ? 0x80 : 0;
    keys[0x11] = (held & 8u) != 0 ? 0x80 : 0;
    SetKeyboardState(keys);
    if (up != 0) {
        PostMessageA(tab, up, held, at(x, y));
    }
    line("  answer", (DWORD)SendMessageA(tab, down, held | (down == 0x0204u ? 2u : 1u), at(x, y)));
    keys[0x10] = 0;
    keys[0x11] = 0;
    SetKeyboardState(keys);
    state();
    drain();
}

static void key(const char *name, WPARAM vk) {
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(tab, 0x0100u, vk, 1));
    state();
}

static HWND parent;
static int center_x[3];
static int center_y;

static void open(DWORD parent_style, DWORD tab_style, HGDIOBJ font) {
    static const char *const names[] = {"General", "Ab", "Advanced"};
    int i;
    logging = FALSE;
    veto = 0;
    /* 見える親とそのタブは、見出しを足してから ShowWindow で見せる。 */
    parent = CreateWindowExA(0, "SakeTabParent", "parent", parent_style & ~WS_VISIBLE, 0, 0, 260, 120, NULL, NULL, GetModuleHandleA(NULL), NULL);
    tab = CreateWindowExA(0, "SysTabControl32", "", WS_CHILD | ((parent_style & WS_VISIBLE) != 0 ? 0 : WS_VISIBLE) | tab_style, 0, 0, 240, 80, parent, (HMENU)7, GetModuleHandleA(NULL), NULL);
    SendMessageA(tab, WM_SETFONT_, (WPARAM)font, 0);
    for (i = 0; i < 3; i++) {
        TCITEM item = {0};
        item.mask = 1;
        item.text = names[i];
        SendMessageA(tab, TCM_INSERTITEMA, (WPARAM)i, (LPARAM)&item);
    }
    for (i = 0; i < 3; i++) {
        RECT r;
        SendMessageA(tab, TCM_GETITEMRECT, (WPARAM)i, (LPARAM)&r);
        center_x[i] = (r.left + r.right) / 2;
        center_y = (r.top + r.bottom) / 2;
        put("  rect");
        field("left", (DWORD)r.left);
        field("top", (DWORD)r.top);
        field("right", (DWORD)r.right);
        field("bottom", (DWORD)r.bottom);
        put("\r\n");
    }
    if ((parent_style & WS_VISIBLE) != 0) {
        ShowWindow(parent, 5);
        UpdateWindow(parent);
        ShowWindow(tab, 5);
    }
    inner = SetWindowLongA(tab, -4, (LONG)(size_t)watched);
    logging = TRUE;
}

static void shut(void) {
    logging = FALSE;
    SetFocus(parent);
    DestroyWindow(parent);
}

static void hits(void) {
    static const int ys[] = {0, 1, 2, 10, 19, 20, 21, 22, 40};
    int x;
    int i;
    logging = FALSE;
    put("== hits\r\n");
    for (i = 0; i < 9; i++) {
        int last = -2;
        put("  y");
        field("at", (DWORD)ys[i]);
        for (x = -2; x < 200; x++) {
            TCHITTEST hit;
            int found;
            hit.pt.x = x;
            hit.pt.y = ys[i];
            hit.flags = 0;
            found = (int)SendMessageA(tab, TCM_HITTEST, 0, (LPARAM)&hit);
            if (found != last) {
                field("x", (DWORD)x);
                field("item", (DWORD)found);
                field("flags", hit.flags);
                last = found;
            }
        }
        put("\r\n");
    }
    logging = TRUE;
}

/* 押すメッセージの後に、離すメッセージも手続きへ送る。 */
static void release(const char *name, UINT down, UINT up, int x, int y) {
    put(name);
    put(":\r\n");
    line("  down", (DWORD)SendMessageA(tab, down, down == 0x0201u ? 1u : down == 0x0204u ? 2u : 0x10u, at(x, y)));
    state();
    line("  up", (DWORD)SendMessageA(tab, up, 0, at(x, y)));
    state();
}

static void send_key(const char *name, WPARAM vk, LPARAM data) {
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(tab, 0x0100u, vk, data));
    state();
}

/* 縦の矢印と送りのキー、キーの知らせへの TRUE、右クリックの知らせへの TRUE、選びの無いタブ。 */
static void more(DWORD parent_style, HGDIOBJ font) {
    put("== more\r\n");
    open(parent_style, 0, font);
    UpdateWindow(tab);
    send_key("key.data", 0x27, 0x014D0001);
    send_key("key.up", 0x26, 1);
    send_key("key.down", 0x28, 1);
    send_key("key.prior", 0x21, 1);
    send_key("key.next", 0x22, 1);
    veto_key = 1;
    send_key("key.answered", 0x27, 1);
    veto_key = 0;
    veto_right = 1;
    release("right.answered", 0x0204u, 0x0205u, center_x[0], center_y);
    veto_right = 0;
    logging = FALSE;
    line("set.none", (DWORD)SendMessageA(tab, TCM_SETCURSEL, (WPARAM)-1, 0));
    logging = TRUE;
    state();
    send_key("none.right", 0x27, 1);
    logging = FALSE;
    SendMessageA(tab, TCM_SETCURSEL, (WPARAM)-1, 0);
    logging = TRUE;
    send_key("none.left", 0x25, 1);
    logging = FALSE;
    SendMessageA(tab, TCM_SETCURSEL, (WPARAM)-1, 0);
    logging = TRUE;
    logging = FALSE;
    SendMessageA(tab, TCM_SETCURSEL, (WPARAM)-1, 0);
    logging = TRUE;
    send_key("none.home", 0x24, 1);
    logging = FALSE;
    SendMessageA(tab, TCM_SETCURSEL, (WPARAM)-1, 0);
    logging = TRUE;
    send_key("none.end", 0x23, 1);
    logging = FALSE;
    SendMessageA(tab, TCM_SETCURSEL, (WPARAM)-1, 0);
    logging = TRUE;
    release("none.click", 0x0201u, 0x0202u, center_x[1], center_y);
    shut();
}

/* フォーカスの有無で違う画素を、行ごとの左端と右端と数で書く。 */
static void focus_pixels(HGDIOBJ font, int selected) {
    static DWORD before[240 * 24];
    HDC dc;
    int x;
    int y;
    put("== focus.pixels\r\n");
    open(0x10CF0000u, 0, font);
    logging = FALSE;
    SetFocus(parent);
    SendMessageA(tab, TCM_SETCURSEL, (WPARAM)selected, 0);
    UpdateWindow(tab);
    dc = GetDC(tab);
    for (y = 0; y < 24; y++) {
        for (x = 0; x < 240; x++) {
            before[y * 240 + x] = GetPixel(dc, x, y);
        }
    }
    SetFocus(tab);
    UpdateWindow(tab);
    for (y = 0; y < 24; y++) {
        int first = -1;
        int last = -1;
        DWORD count = 0;
        DWORD dark = 0;
        for (x = 0; x < 240; x++) {
            DWORD now = GetPixel(dc, x, y);
            if (now != before[y * 240 + x]) {
                if (first < 0) {
                    first = x;
                }
                last = x;
                count++;
                dark += now == 0;
            }
        }
        if (count != 0) {
            put("  row");
            field("y", (DWORD)y);
            field("first", (DWORD)first);
            field("last", (DWORD)last);
            field("count", count);
            field("black", dark);
            field("at.first", GetPixel(dc, first, y));
            put("\r\n");
        }
    }
    SetFocus(parent);
    UpdateWindow(tab);
    {
        DWORD left = 0;
        for (y = 0; y < 24; y++) {
            for (x = 0; x < 240; x++) {
                left += GetPixel(dc, x, y) != before[y * 240 + x];
            }
        }
        line("  after.kill", left);
    }
    ReleaseDC(tab, dc);
    shut();
}

static void sent(const char *name, UINT msg, WPARAM wparam, LPARAM lparam) {
    put(name);
    put(":\r\n");
    line("  answer", (DWORD)SendMessageA(tab, msg, wparam, lparam));
}

/* 実際の入力で届くほかのメッセージと、見えるタブの描き直し。 */
static LPARAM on_screen(int x, int y) {
    RECT r;
    GetWindowRect(tab, &r);
    return at(r.left + x, r.top + y);
}

static void others(HGDIOBJ font) {
    put("== others\r\n");
    open(0x10CF0000u, 0, font);
    UpdateWindow(tab);
    put("painted:\r\n");
    UpdateWindow(tab);
    mouse("painted.click", 0x0201u, 0x0202u, center_x[1], center_y, 0);
    sent("nchittest.item", 0x0084u, 0, on_screen(center_x[0], center_y));
    sent("nchittest.past", 0x0084u, 0, on_screen(230, center_y));
    sent("nchittest.body", 0x0084u, 0, on_screen(10, 60));
    sent("nchittest.outside", 0x0084u, 0, on_screen(250, 100));
    sent("setcursor", 0x0020u, (WPARAM)tab, at(1, 0x0201));
    sent("mouseactivate", 0x0021u, (WPARAM)parent, at(1, 0x0201));
    sent("mousemove.item", 0x0200u, 0, at(center_x[2], center_y));
    sent("mousemove.body", 0x0200u, 0, at(10, 60));
    sent("mouseleave", 0x02A3u, 0, 0);
    sent("capturechanged", 0x0215u, 0, 0);
    sent("cancelmode", 0x001Fu, 0, 0);
    sent("rdouble", 0x0206u, 2, at(center_x[0], center_y));
    sent("mdouble", 0x0209u, 16, at(center_x[0], center_y));
    sent("keyup", 0x0101u, 0x27, 1);
    sent("char", 0x0102u, 0x20, 1);
    sent("syskeydown", 0x0104u, 0x27, 1);
    SetFocus(parent);
    sent("setfocus", 0x0007u, (WPARAM)parent, 0);
    sent("killfocus", 0x0008u, (WPARAM)parent, 0);
    state();
    shut();
}

static void releases(const char *name, DWORD parent_style, DWORD tab_style, HGDIOBJ font) {
    put("== ");
    put(name);
    put("\r\n");
    open(parent_style, tab_style, font);
    release("left.other", 0x0201u, 0x0202u, center_x[1], center_y);
    release("left.same", 0x0201u, 0x0202u, center_x[1], center_y);
    release("left.past", 0x0201u, 0x0202u, 230, center_y);
    release("left.body", 0x0201u, 0x0202u, 10, 60);
    release("right.other", 0x0204u, 0x0205u, center_x[0], center_y);
    release("right.past", 0x0204u, 0x0205u, 230, center_y);
    release("middle.other", 0x0207u, 0x0208u, center_x[2], center_y);
    put("up.alone:\r\n");
    line("  up", (DWORD)SendMessageA(tab, 0x0202u, 0, at(center_x[2], center_y)));
    state();
    put("down.there.up.here:\r\n");
    line("  down", (DWORD)SendMessageA(tab, 0x0201u, 1, at(center_x[2], center_y)));
    line("  up", (DWORD)SendMessageA(tab, 0x0202u, 0, at(center_x[0], center_y)));
    state();
    shut();
}

static void clicks(const char *name, DWORD parent_style, DWORD tab_style, HGDIOBJ font) {
    put("== ");
    put(name);
    put("\r\n");
    open(parent_style, tab_style, font);
    mouse("click.second", 0x0201u, 0x0202u, center_x[1], center_y, 0);
    mouse("click.same", 0x0201u, 0x0202u, center_x[1], center_y, 0);
    mouse("click.third", 0x0201u, 0x0202u, center_x[2], center_y, 0);
    mouse("click.past", 0x0201u, 0x0202u, 230, center_y, 0);
    mouse("click.body", 0x0201u, 0x0202u, 10, 60, 0);
    mouse("right.first", 0x0204u, 0x0205u, center_x[0], center_y, 0);
    mouse("double.first", 0x0203u, 0x0202u, center_x[0], center_y, 0);
    mouse("ctrl.click", 0x0201u, 0x0202u, center_x[1], center_y, 8);
    veto = 1;
    mouse("veto.click", 0x0201u, 0x0202u, center_x[2], center_y, 0);
    veto = 0;
    key("key.right", 0x27);
    key("key.right", 0x27);
    key("key.right", 0x27);
    key("key.left", 0x25);
    key("key.home", 0x24);
    key("key.end", 0x23);
    key("key.space", 0x20);
    key("key.letter", 0x41);
    veto = 1;
    key("key.veto", 0x25);
    veto = 0;
    shut();
}

static void fresh(const char *name, HGDIOBJ font, int item, DWORD tab_style) {
    put("== ");
    put(name);
    put("\r\n");
    open(0x80000000u, tab_style, font);
    SetFocus(parent);
    mouse(name, 0x0201u, 0x0202u, center_x[item], center_y, 0);
    shut();
}

void entry(void) {
    DWORD fonts = 0;
    HGDIOBJ font;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("tabclick: start\r\n");
    InitCommonControls();
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, "SakeDlg Probe");
    {
        WNDCLASSA wc = {0};
        wc.proc = proc;
        wc.instance = GetModuleHandleA(NULL);
        wc.class_name = "SakeTabParent";
        line("class", (DWORD)(RegisterClassA(&wc) != 0));
    }
    clicks("hidden", 0x80000000u, 0, font);
    clicks("visible", 0x10CF0000u, 0, font);
    fresh("fresh.other", font, 1, 0);
    fresh("fresh.selected", font, 0, 0);
    fresh("focus.never", font, 1, 0x8000u);
    fresh("focus.button.down", font, 0, 0x1000u);
    fresh("focus.button.down.other", font, 1, 0x1000u);
    fresh("focus.never.selected", font, 0, 0x8000u);
    put("== focus.button.down.visible\r\n");
    open(0x10CF0000u, 0x1000u, font);
    SetFocus(parent);
    UpdateWindow(tab);
    release("focus.button.down.visible", 0x0201u, 0x0202u, center_x[1], center_y);
    shut();
    releases("releases", 0x80000000u, 0, font);
    releases("releases.visible", 0x10CF0000u, 0, font);
    more(0x80000000u, font);
    focus_pixels(font, 0);
    focus_pixels(font, 2);
    others(font);
    open(0x80000000u, 0, font);
    hits();
    logging = FALSE;
    SendMessageA(tab, TCM_SETCURSEL, 1, 0);
    logging = TRUE;
    hits();
    shut();
    put("tabclick: end\r\n");
    ExitProcess(42);
}
