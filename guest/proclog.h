/* W のウィンドウの手続きに届くメッセージを、入れ子の深さをつけて全て書く。書き方は guest/showpopcap.c と同じ
 * (DC・スレッドの番号・CREATESTRUCT や文字の入れ物の番地などの実行ごとに変わる値は書かない)。既定の処理は DefWindowProcW。 */
#ifndef SAKE_GUEST_PROCLOG_H
#define SAKE_GUEST_PROCLOG_H

#include "out.h"
#include "userw.h"

IMPORT BOOL WINAPI IsWindow(HWND hwnd);

#define MARK 1234u
#define WM_ACTIVATEAPP 0x001Cu
#define WM_SETCURSOR 0x0020u
#define WM_GETMINMAXINFO 0x0024u
#define WM_ERASEBKGND 0x0014u
#define WM_PAINT 0x000Fu
#define WM_SETTEXT 0x000Cu
#define WM_GETTEXT 0x000Du
#define WM_GETOBJECT 0x003Du
#define WM_WINDOWPOSCHANGING 0x0046u
#define WM_WINDOWPOSCHANGED 0x0047u
#define WM_GETICON 0x007Fu
#define WM_STYLECHANGING 0x007Cu
#define WM_STYLECHANGED 0x007Du
#define WM_IME_NOTIFY 0x0282u
#define WM_IME_REQUEST 0x0288u
#define SWP_NOZORDER 0x0004u

static int depth;
static HICON class_icon;

static inline void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static inline void put_rect(const char *name, const RECT *rect) {
    put_value(name, (DWORD)rect->left);
    put(",");
    put_hex((DWORD)rect->top);
    put(",");
    put_hex((DWORD)rect->right);
    put(",");
    put_hex((DWORD)rect->bottom);
}

/* UTF-16 の文字列の単位を全て書く (NULL なら何も書かない)。 */
static inline void put_wide(const char *name, const WCHAR *text) {
    put(name);
    put("=");
    while (text != NULL && *text != 0) {
        put_hex(*text);
        put(".");
        text++;
    }
}

static inline void indent(void) {
    int i;
    for (i = 0; i < depth; i++) {
        put("  ");
    }
}

static inline void put_message(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg != WM_ERASEBKGND && msg != WM_PAINT && msg != WM_SETCURSOR) {
        put_value(" wparam", wparam);
    }
    switch (msg) {
    case WM_SETCURSOR:
        put_value(" wparam_same", (HWND)wparam == hwnd);
        put_value(" lparam", (DWORD)lparam);
        break;
    case WM_NCCALCSIZE:
        put_rect(" before", (const RECT *)lparam);
        if (wparam != 0) {
            put_value(" pos_flags", (*(const WINDOWPOS *const *)((const RECT *)lparam + 3))->flags);
        }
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
        /* 済んだ知らせの SWP_NOZORDER は、他のプロセスのウィンドウとの Z 順が替わったかで実行ごとに変わるので外す。 */
        put_value(" flags", msg == WM_WINDOWPOSCHANGED ? pos->flags & ~SWP_NOZORDER : pos->flags);
        put_value(" after", pos->after == NULL ? 0u : (pos->after == hwnd ? 1u : 2u));
        break;
    }
    case WM_GETMINMAXINFO: {
        const POINT *points = (const POINT *)lparam;
        DWORD i;
        for (i = 1; i < 5; i++) {
            put(" ");
            put_hex((DWORD)points[i].x);
            put(",");
            put_hex((DWORD)points[i].y);
        }
        break;
    }
    case WM_STYLECHANGING:
    case WM_STYLECHANGED:
        put_value(" old", ((const DWORD *)lparam)[0]);
        put_value(" new", ((const DWORD *)lparam)[1]);
        break;
    case 0x0210u: /* WM_PARENTNOTIFY の lparam は子のハンドルで、値は実行ごとに変わる。 */
        put_value(" child", IsWindow((HWND)lparam));
        break;
    case WM_SETTEXT:
        put_wide(" text", (const WCHAR *)lparam);
        break;
    case WM_NCCREATE:
    case WM_CREATE: {
        const CREATESTRUCTW *made = (const CREATESTRUCTW *)lparam;
        put_value(" at", (DWORD)made->x);
        put(",");
        put_hex((DWORD)made->y);
        put(",");
        put_hex((DWORD)made->cx);
        put(",");
        put_hex((DWORD)made->cy);
        put_value(" style", (DWORD)made->style);
        put_value(" ex", made->ex_style);
        put_value(" parent", made->parent != NULL);
        put_value(" menu", made->menu != NULL);
        put_value(" params", (DWORD)made->create_params);
        put_wide(" name", made->name);
        /* アトムで作ると、クラスの欄は文字列でなくアトム (値は実行ごとに変わるので書かない)。 */
        if (((DWORD)made->class_name >> 16) == 0) {
            put(" class_atom");
        } else {
            put_wide(" class", made->class_name);
        }
        break;
    }
    case WM_ACTIVATEAPP:
    case WM_ERASEBKGND:
    case WM_PAINT:
    case WM_GETTEXT:
    case 0x0094u:
    case 0x0095u:
        break;
    default:
        put_value(" lparam", (DWORD)lparam);
        break;
    }
}

static inline LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD entered;
    /* WM_IME_NOTIFY と WM_IME_REQUEST は、機械の IME が送るかどうかを決める。 */
    if (msg >= 0xC000u || (msg == WM_GETICON && lparam != 0) || msg == WM_GETOBJECT || msg == WM_IME_NOTIFY || msg == WM_IME_REQUEST) {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    entered = GetLastError();
    indent();
    put("proc");
    put_value(" msg", msg);
    put_value(" error", entered);
    put_message(hwnd, msg, wparam, lparam);
    put("\r\n");
    depth++;
    SetLastError(entered);
    result = DefWindowProcW(hwnd, msg, wparam, lparam);
    entered = GetLastError();
    depth--;
    indent();
    put("ret");
    put_value(" msg", msg);
    if (msg == WM_GETICON) {
        put_value(" result_zero", result == 0);
        put_value(" result_class", (HICON)result == class_icon);
    } else {
        put_value(" result", (DWORD)result);
    }
    if (msg == WM_NCCALCSIZE) {
        put_rect(" after", (const RECT *)lparam);
    }
    put_value(" error", entered);
    put("\r\n");
    SetLastError(entered);
    return result;
}

#endif
