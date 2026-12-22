/*
 * ウィンドウを見せる測定のゲストに共通の、メッセージを入れ子の深さをつけて全て書く手続き (`proc`) と、値と長方形の書き方。
 * WM_GETMINMAXINFO・WM_NCCREATE・WM_CREATE の lParam (番地)、他のプロセスが送る WM_GETOBJECT は書かない。
 * SHOWLOG_IME_VARIES を定めると、IME の状態で変わる WM_IME_NOTIFY と WM_SETFOCUS のときの最後のエラー、合成器の都合で
 * ときどき届く WM_SYNCPAINT も書かない。SHOWLOG_POS_FLAGS を定めると、WM_NCCALCSIZE の WINDOWPOS の旗も書く。
 * SHOWLOG_REGIONS を定めると、WM_NCPAINT の wParam が領域なら、番地の代わりにその種類と箱と、窓の左上・題名の欄とクライアントの
 * 中の点が入るかを書く (gdi32 も要る)。SHOWLOG_MOUSE_VARIES を定めると、カーソルの位置と動かした時で変わるマウスのメッセージを書かない。様式の変化は前と
 * 後の様式、メニューの行を描くメッセージは旗・項目の状態・位置、WM_SETTINGCHANGE は wParam だけを書く。out.h と user.h の後に読む。
 */
#ifndef SHOWLOG_H
#define SHOWLOG_H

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
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);

#define MARK 1234u
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETOBJECT 0x003Du
#define WM_NCCREATE 0x0081u
#define WM_GETMINMAXINFO 0x0024u
#define WM_NCHITTEST 0x0084u
#define WM_MOUSEMOVE 0x0200u
#define WM_SETTINGCHANGE 0x001Au
#define WM_STYLECHANGING 0x007Cu
#define WM_STYLECHANGED 0x007Du
#define WM_PARENTNOTIFY 0x0210u
#define WM_UAHDRAWMENU 0x0091u
#define WM_UAHDRAWMENUITEM 0x0092u
#define WM_UAHINITMENU 0x0093u

/* 合成器の都合で画面の切り替えの後に届く、名前の無いメッセージ。 */
#define WM_COMPOSED 0x0164u
#define WM_SYNCPAINT 0x0088u
#define WM_IME_NOTIFY 0x0282u
#define WM_SETFOCUS 0x0007u

#ifdef SHOWLOG_IME_VARIES
#define VARIES(msg) ((msg) == WM_SYNCPAINT || (msg) == WM_IME_NOTIFY)
#define ERROR_VARIES(msg) ((msg) == WM_SETFOCUS)
#else
#define VARIES(msg) 0
#define ERROR_VARIES(msg) 0
#endif

#ifdef SHOWLOG_REGIONS
IMPORT int WINAPI GetRgnBox(HANDLE region, RECT *rect);
IMPORT BOOL WINAPI PtInRegion(HANDLE region, int x, int y);
#define REGION(msg, wparam) ((msg) == 0x0085u && (wparam) != 1)
#else
#define REGION(msg, wparam) 0
#endif

#ifdef SHOWLOG_MOUSE_VARIES
#define MOUSE_VARIES(msg) ((msg) == WM_NCHITTEST || (msg) == WM_SETCURSOR || (msg) == WM_MOUSEMOVE)
#else
#define MOUSE_VARIES(msg) 0
#endif

static int depth;
static HICON class_icon;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_rect(const char *name, const RECT *rect) {
    put(name);
    put("=");
    put_hex((DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

static void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    RECT before;
    DWORD entered;
    if (msg >= 0xC000u || (msg == 0x007Fu && lparam != 0) || msg == WM_GETOBJECT || msg == WM_COMPOSED || VARIES(msg) || MOUSE_VARIES(msg)) {
        return DefWindowProcA(hwnd, msg, wparam, lparam);
    }
    entered = GetLastError();
    indent();
    put("proc");
    put_value(" msg", msg);
    if (!ERROR_VARIES(msg)) {
        put_value(" error", entered);
    }
    if (msg != WM_ERASEBKGND && msg != WM_PAINT && msg != WM_SETCURSOR && !REGION(msg, wparam)) {
        put_value(" wparam", wparam);
    }
    if (msg == WM_SETCURSOR) {
        put_value(" wparam_same", (HWND)wparam == hwnd);
    }
#ifdef SHOWLOG_REGIONS
    if (REGION(msg, wparam)) {
        RECT box;
        RECT outer;
        put_value(" region", (DWORD)GetRgnBox((HANDLE)wparam, &box));
        put_rect(" box", &box);
        GetWindowRect(hwnd, &outer);
        put_value(" corner", (DWORD)PtInRegion((HANDLE)wparam, outer.left, outer.top));
        put_value(" caption", (DWORD)PtInRegion((HANDLE)wparam, outer.left + 100, outer.top + 20));
        put_value(" inside", (DWORD)PtInRegion((HANDLE)wparam, outer.left + 100, outer.top + 200));
    }
#endif
    switch (msg) {
    case WM_NCCALCSIZE:
        before = *(RECT *)lparam;
        put_rect(" before", &before);
#ifdef SHOWLOG_POS_FLAGS
        if (wparam != 0) {
            put_value(" pos_flags", (*(const WINDOWPOS *const *)(lparam + 3 * sizeof(RECT)))->flags);
        }
#endif
        break;
    case WM_STYLECHANGING:
    case WM_STYLECHANGED:
        put_value(" old", ((const DWORD *)lparam)[0]);
        put_value(" new", ((const DWORD *)lparam)[1]);
        break;
    case WM_UAHDRAWMENU:
    case WM_UAHINITMENU:
        put_value(" flags", ((const DWORD *)lparam)[2]);
        break;
    case WM_UAHDRAWMENUITEM:
        put_value(" flags", ((const DWORD *)lparam)[14]);
        put_value(" state", ((const DWORD *)lparam)[4]);
        put_value(" position", ((const DWORD *)lparam)[15]);
        break;
    case WM_WINDOWPOSCHANGING:
    case WM_WINDOWPOSCHANGED: {
        const WINDOWPOS *pos = (const WINDOWPOS *)lparam;
        put_value(" pos", (DWORD)pos->x);
        put(",");
        put_hex((DWORD)pos->y);
        put(",");
        put_hex((DWORD)pos->cx);
        put(",");
        put_hex((DWORD)pos->cy);
        put_value(" flags", pos->flags);
        put_value(" after", pos->after == NULL ? 0u : (pos->after == hwnd ? 1u : 2u));
        break;
    }
    /* 作った子のハンドル。 */
    case WM_PARENTNOTIFY:
    case WM_ACTIVATEAPP:
        break;
    case WM_GETMINMAXINFO:
    case WM_NCCREATE:
    case WM_CREATE:
    case WM_ERASEBKGND:
    case WM_PAINT:
    case 0x0094u:
    case 0x0095u:
    case WM_SETTINGCHANGE:
        break;
    default:
        if (msg != WM_NCCALCSIZE) {
            put_value(" lparam", (DWORD)lparam);
        }
        break;
    }
    put("\r\n");
    depth++;
    result = DefWindowProcA(hwnd, msg, wparam, lparam);
    depth--;
    indent();
    put("ret");
    put_value(" msg", msg);
    if (msg == 0x007Fu) {
        put_value(" result_zero", result == 0);
        put_value(" result_class", (HICON)result == class_icon);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_rect(" after", (RECT *)lparam);
    }
    put("\r\n");
    return result;
}

#endif
