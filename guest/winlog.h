/* ウィンドウの手続きに届くメッセージを入れ子の深さをつけて書く、ウィンドウの家族 (持ち主・子) のゲストの共通の書き方。
 *
 * ハンドルの値は実行のたびに変わるので、watch で名前をつけたウィンドウは名前で、0 は 0 で、他は other で書く。番地の lParam は
 * 書かずに、指す先の欄 (CREATESTRUCTA・WINDOWPOS・NCCALCSIZE_PARAMS・STYLESTRUCT) を書く。他のプロセスが送る WM_GETOBJECT と lParam のある WM_GETICON、
 * 登録したメッセージ (0xC000 から)、IME の設定で変わる WM_IME_NOTIFY、入れ物の番地を渡す
 * 文書に無い 0x0164 は書かない。WM_SETFOCUS に入ったときの最後のエラーも、入力文脈の準備 (IME の設定で変わる) が替えるので書かない。 */
#ifndef SAKE_GUEST_WINLOG_H
#define SAKE_GUEST_WINLOG_H

#include "out.h"
#include "user.h"

typedef struct {
    HWND hwnd;
    HWND after;
    int x;
    int y;
    int cx;
    int cy;
    UINT flags;
} WINDOWPOS;

IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);

#define MARK 1234u
#define WM_ACTIVATE 0x0006u
#define WM_GETTEXT 0x000Du
#define WM_GETTEXTLENGTH 0x000Eu
#define WM_SETFOCUS 0x0007u
#define WM_KILLFOCUS 0x0008u
#define WM_PAINT 0x000Fu
#define WM_ERASEBKGND 0x0014u
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETMINMAXINFO 0x0024u
#define WM_GETOBJECT 0x003Du
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_STYLECHANGING 0x007Cu
#define WM_STYLECHANGED 0x007Du
#define WM_GETICON 0x007Fu
#define WM_NCPAINT 0x0085u
#define WM_NCACTIVATE 0x0086u
#define WM_SYNCPAINT 0x0088u
#define WM_NCHITTEST 0x0084u
#define WM_NCMOUSEMOVE 0x00A0u
#define WM_MOUSEMOVE 0x0200u
#define WM_PARENTNOTIFY 0x0210u
#define WM_IME_SETCONTEXT 0x0281u
#define WM_IME_NOTIFY 0x0282u
#define WM_NCMOUSELEAVE 0x02A2u
#define WM_PRINTCLIENT 0x0318u
#define GWL_ID (-12)
#define GWL_HWNDPARENT (-8)
#define GWL_STYLE (-16)
#define GWL_EXSTYLE (-20)
#define GW_OWNER 4u
#define GW_CHILD 5u
#ifndef WATCHED
#define WATCHED 8
#endif

static int depth;
static int logging;
/* 見えるウィンドウを他のプロセスが見に来る間は、その度に変わる最後のエラーと、題名の問い合わせ (WM_GETTEXT・WM_GETTEXTLENGTH) と合成器の描き直し (WM_SYNCPAINT) を書かない。 */
static int watched_by_others;
/* 見えるウィンドウのある間 1 にすると、他のプロセスの問い合わせと、マウスの位置で来るかどうかが変わるメッセージを書かない (最後のエラーは書く)。 */
static int on_screen;
/* マウスの操作をしないシナリオで、非クライアント領域の離脱も書かない窓。既定では窓を選ばない。 */
static HWND incidental_nc_leave;
/* 1 の間は手続きに届くメッセージの行に最後のエラーを書かない (見えるウィンドウの描き直しの途中の値は実行ごとに変わる)。呼び出しの答えには書く。 */
static int hide_errors;
/* WM_ACTIVATE に入ったときの最後のエラーが、同じ exe でも回ごとに 0 か前の値のままかで変わるシナリオは、立てて書かない。 */
static int activate_varies;
/* 画面の座標の長方形から引く点 (置き場が画面の大きさで変わるダイアログでは、そのクライアントの左上)。 */
static POINT origin;
static HWND watched[WATCHED];
static const char *watched_names[WATCHED];

static inline void watch(int slot, HWND hwnd, const char *name) {
    /* 欄の外へ書くと、隣の表が壊れて別の名前や字下げになる。 */
    if (slot < 0 || slot >= WATCHED) {
        put("watch: slot out of range\r\n");
        ExitProcess(97);
    }
    watched[slot] = hwnd;
    watched_names[slot] = name;
}

static inline void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

/* ウィンドウの値の名前 (NULL は 0、名前をつけたものはその名前、他は other)。 */
static inline void put_window(const char *name, HWND hwnd) {
    int i;
    put(name);
    put("=");
    if (hwnd == NULL) {
        put("0");
        return;
    }
    for (i = 0; i < WATCHED; i++) {
        if (watched[i] == hwnd) {
            put(watched_names[i]);
            return;
        }
    }
    put("other");
}

/* 名前をつけたウィンドウならその名前、他は値。 */
static inline void put_named(const char *name, DWORD value) {
    int i;
    for (i = 0; i < WATCHED; i++) {
        if (value != 0 && (DWORD)(__SIZE_TYPE__)watched[i] == value) {
            put_window(name, (HWND)(__SIZE_TYPE__)value);
            return;
        }
    }
    put_value(name, value);
}

/* WINDOWPOS の後ろの窓 (-2 から 1 は値、他は名前)。 */
static inline void put_after(const char *name, HWND hwnd) {
    if ((DWORD)(__SIZE_TYPE__)hwnd + 2u <= 3u) {
        put_value(name, (DWORD)(__SIZE_TYPE__)hwnd);
    } else {
        put_window(name, hwnd);
    }
}

static inline void put_four(const char *name, int a, int b, int c, int d) {
    put(name);
    put("=");
    put_hex((DWORD)a);
    put(",");
    put_hex((DWORD)b);
    put(",");
    put_hex((DWORD)c);
    put(",");
    put_hex((DWORD)d);
}

static inline void put_rect(const char *name, const RECT *rect) {
    put_four(name, rect->left, rect->top, rect->right, rect->bottom);
}

/* マウスの位置で来るかどうかが変わるメッセージ。 */
static inline int from_mouse(UINT msg) {
    return msg == WM_SETCURSOR || msg == WM_NCHITTEST || msg == WM_NCMOUSEMOVE || msg == WM_MOUSEMOVE;
}

/* 画面の座標の長方形。 */
static inline void put_screen_rect(const char *name, const RECT *rect) {
    put_four(name, rect->left - origin.x, rect->top - origin.y, rect->right - origin.x, rect->bottom - origin.y);
}

static inline void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static inline int unlogged(UINT msg, LPARAM lparam) {
    if ((watched_by_others || on_screen) && (msg == WM_GETTEXT || msg == WM_GETTEXTLENGTH || msg == WM_SYNCPAINT)) {
        return 1;
    }
    if (on_screen && from_mouse(msg)) {
        return 1;
    }
    return !logging || msg >= 0xC000u || msg == WM_GETOBJECT || msg == WM_IME_NOTIFY || msg == 0x0164u || (msg == WM_GETICON && lparam != 0);
}

/* 指定した窓の、外からのマウス位置による通知だけ。文書どおりの引数でなければ書く。 */
static inline int unlogged_nc_leave(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return on_screen && incidental_nc_leave != NULL && hwnd == incidental_nc_leave && msg == WM_NCMOUSELEAVE && wparam == 0 && lparam == 0;
}

/* メッセージの引数を書く。 */
static inline void put_arguments(UINT msg, WPARAM wparam, LPARAM lparam) {
    switch (msg) {
    case WM_NCCALCSIZE:
        put_value(" wparam", wparam);
        put_screen_rect(" rect", (const RECT *)lparam);
        if (wparam != 0) {
            const RECT *rects = (const RECT *)lparam;
            const WINDOWPOS *pos = *(const WINDOWPOS *const *)(rects + 3);
            put_screen_rect(" old_window", rects + 1);
            put_screen_rect(" old_client", rects + 2);
            put_value(" pos_flags", pos->flags);
            put_after(" pos_after", pos->after);
        }
        break;
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" wparam", wparam);
        put_four(" pos", pos->x, pos->y, pos->cx, pos->cy);
        put_value(" flags", pos->flags);
        put_after(" after", pos->after);
        break;
    }
    case WM_NCCREATE:
    case WM_CREATE: {
        const CREATESTRUCTA *create = (const CREATESTRUCTA *)lparam;
        put_value(" wparam", wparam);
        put_four(" pos", create->x, create->y, create->cx, create->cy);
        put_value(" style", (DWORD)create->style);
        put_value(" ex_style", create->ex_style);
        put_window(" parent", create->parent);
        put_value(" menu", (DWORD)(__SIZE_TYPE__)create->menu);
        put_value(" param", (DWORD)(__SIZE_TYPE__)create->create_params);
        break;
    }
    case WM_STYLECHANGING:
    case WM_STYLECHANGED:
        put_value(" wparam", wparam);
        put_value(" old", ((const DWORD *)lparam)[0]);
        put_value(" new", ((const DWORD *)lparam)[1]);
        break;
    case WM_PARENTNOTIFY:
        put_value(" wparam", wparam);
        put_window(" window", (HWND)lparam);
        break;
    case WM_ACTIVATE:
        put_value(" wparam", wparam);
        put_window(" window", (HWND)lparam);
        break;
    case WM_SETFOCUS:
    case WM_KILLFOCUS:
        put_window(" window", (HWND)wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    case WM_NCPAINT:
        put_value(" whole", wparam == 1);
        break;
    case WM_SETCURSOR:
        put_window(" window", (HWND)wparam);
        break;
    case WM_ERASEBKGND:
    case WM_PRINTCLIENT:
        put_value(" dc", wparam != 0);
        put_value(" lparam", (DWORD)lparam);
        break;
    case WM_ACTIVATEAPP:
        put_value(" wparam", wparam);
        break;
    case WM_NCACTIVATE:
        put_value(" wparam", wparam);
        put_named(" lparam", (DWORD)lparam);
        break;
    case WM_GETMINMAXINFO:
    case 0x0091u:
    case 0x0092u:
    case 0x0093u:
    case 0x0094u:
    case 0x0095u:
        break;
    default:
        put_value(" wparam", wparam);
        put_value(" lparam", (DWORD)lparam);
        break;
    }
}

/* 手続きに入った印。最後のエラーは DefWindowProcA に渡るまで変えない。 */
static inline void enter(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    indent();
    put_window("proc", hwnd);
    put_value(" msg", msg);
    if (msg != WM_SETFOCUS && !(msg == WM_ACTIVATE && activate_varies) && !watched_by_others && !hide_errors) {
        put_value(" error", error);
    }
    put_arguments(msg, wparam, lparam);
    put("\r\n");
    depth++;
    SetLastError(error);
}

static inline void leave(HWND hwnd, UINT msg, LPARAM lparam, LRESULT result) {
    DWORD error = GetLastError();
    depth--;
    indent();
    put_window("ret", hwnd);
    put_value(" msg", msg);
    if (msg == WM_GETICON) {
        put_value(" found", result != 0);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_screen_rect(" after", (const RECT *)lparam);
    }
    put("\r\n");
    SetLastError(error);
}

/* 全て書いて DefWindowProcA に任せる手続き。 */
static inline LRESULT CALLBACK log_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    if (unlogged(msg, lparam) || unlogged_nc_leave(hwnd, msg, wparam, lparam)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    enter(hwnd, msg, wparam, lparam);
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

static inline void call_begin(const char *name) {
    indent();
    put(name);
    put(".call\r\n");
    depth++;
    SetLastError(MARK);
}

static inline void call_end(const char *name, DWORD result) {
    DWORD error = GetLastError();
    depth--;
    indent();
    put(name);
    put_value(" result", result);
    if (!watched_by_others) {
        put_value(" error", error);
    }
    put("\r\n");
}

/* 家族の問い: GetParent・GetWindow・GetWindowLongA の答えと最後のエラー。 */
static inline void put_family(const char *name, HWND hwnd) {
    RECT rect;
    HWND answer;
    DWORD error;
    put(name);
    SetLastError(MARK);
    answer = GetParent(hwnd);
    error = GetLastError();
    put_window(" parent", answer);
    put_value(":", error);
    SetLastError(MARK);
    answer = GetWindow(hwnd, GW_OWNER);
    error = GetLastError();
    put_window(" owner", answer);
    put_value(":", error);
    SetLastError(MARK);
    answer = GetWindow(hwnd, GW_CHILD);
    error = GetLastError();
    put_window(" child", answer);
    put_value(":", error);
    SetLastError(MARK);
    answer = (HWND)(__SIZE_TYPE__)GetWindowLongA(hwnd, GWL_HWNDPARENT);
    error = GetLastError();
    put_window(" long_parent", answer);
    put_value(":", error);
    put_value(" id", (DWORD)GetWindowLongA(hwnd, GWL_ID));
    put_value(" style", (DWORD)GetWindowLongA(hwnd, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(hwnd, GWL_EXSTYLE));
    put_value(" visible", (DWORD)IsWindowVisible(hwnd));
    GetWindowRect(hwnd, &rect);
    put_screen_rect(" window", &rect);
    GetClientRect(hwnd, &rect);
    put_rect(" client", &rect);
    put("\r\n");
}

/* 作る間はハンドルがまだ分からないので、名前の無いウィンドウに届いた最初のメッセージの宛て先に name_next の名前をつけてから書く手続き。 */
static int naming = -1;
static const char *naming_name;

static inline void name_next(int slot, const char *name) {
    naming = slot;
    naming_name = name;
}

static inline int is_watched(HWND hwnd) {
    int i;
    for (i = 0; i < WATCHED; i++) {
        if (hwnd != NULL && watched[i] == hwnd) {
            return 1;
        }
    }
    return 0;
}

static inline void name_first(HWND hwnd) {
    if (naming >= 0 && !is_watched(hwnd)) {
        watch(naming, hwnd, naming_name);
        naming = -1;
    }
}

static inline LRESULT CALLBACK naming_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    name_first(hwnd);
    return log_proc(hwnd, msg, wparam, lparam);
}

/* 投函されたメッセージを無くなるまで取り出して配り、名前をつけたウィンドウ宛てのものを書く (IME のウィンドウやシステムの時計の宛て先の
 * ものは、来る順が実行ごとに変わる)。 */
static inline void drain(void) {
    MSG msg;
    int i;
    for (i = 0; i < 40 && PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE); i++) {
        if (is_watched(msg.hwnd) && !unlogged(msg.message, msg.lparam) && !unlogged_nc_leave(msg.hwnd, msg.message, msg.wparam, msg.lparam)) {
            put_window("peek", msg.hwnd);
            put_value(" msg", msg.message);
            put_value(" wparam", msg.wparam);
            put_value(" lparam", (DWORD)msg.lparam);
            put("\r\n");
        }
        DispatchMessageA(&msg);
    }
    put_value("peeked_all", i < 40);
    put("\r\n");
}

#endif
