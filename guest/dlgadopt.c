/*
 * 隠れた持ち主つきの、フォーカスのあるボタンのあるダイアログを子の様式に書き換え、SetParent で持ち主の子にするゲスト
 * (user32。Notepad++ は隠れたダイアログをこうして入れ子の板にする。クラスはダイアログのまま)。
 *
 * SetParent の間にダイアログの手続きと持ち主が受けるメッセージ、返り値、最後のエラー、後の親・持ち主・フォーカス・様式・
 * 長方形を書く。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT HWND WINAPI CreateDialogIndirectParamA(HINSTANCE instance, const void *tmpl, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI SetParent(HWND child, HWND parent);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT command);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI IsChild(HWND parent, HWND hwnd);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
#ifdef _WIN64
typedef long long LONG_PTR;
IMPORT LONG_PTR WINAPI SetWindowLongPtrA(HWND hwnd, int index, LONG_PTR value);
IMPORT LONG_PTR WINAPI GetWindowLongPtrA(HWND hwnd, int index);
#define SET_LONG SetWindowLongPtrA
#define GET_LONG GetWindowLongPtrA
#else
typedef long LONG_PTR;
IMPORT LONG WINAPI SetWindowLongA(HWND hwnd, int index, LONG value);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
#define SET_LONG SetWindowLongA
#define GET_LONG GetWindowLongA
#endif

#define CLASS_NAME "SakeDlgAdopt"
#define GWL_STYLE_INDEX (-16)
#define GWL_EXSTYLE_INDEX (-20)

typedef unsigned short WORD;

static WORD words[128];
static DWORD used;
static HWND owner, dialog, button;
static int logging;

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

/* 隠れた、題名の欄と大きさを変える枠のあるポップアップ で、ボタンが一つ。 */
static void build(void) {
    dword_(0x80cc0000u);
    dword_(0);
    word_(1);
    units_(5, 6, 100, 50);
    word_(0);
    word_(0);
    text_("Sake adopted");
    if (used & 1) {
        word_(0);
    }
    dword_(0x50010000u);
    dword_(0);
    units_(20, 20, 60, 14);
    word_(1);
    word_(0xFFFF);
    word_(0x0080);
    text_("Accept");
    word_(0);
}

static const char *whose(HWND hwnd) {
    if (hwnd == NULL)
        return "none";
    if (hwnd == owner)
        return "owner";
    if (hwnd == GetDesktopWindow())
        return "desktop";
    if (hwnd == dialog)
        return "dialog";
    return hwnd == button ? "button" : "other";
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void log_message(const char *who, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    if (!logging)
        return;
    put("  ");
    put(who);
    put_value(" msg", msg);
    /* WM_SETFOCUS と WM_KILLFOCUS の WPARAM は相手のウィンドウ。 */
    if (msg == 0x0007u || msg == 0x0008u) {
        put(" other=");
        put(whose((HWND)wparam));
    } else {
        put_value(" wparam", (DWORD)wparam);
    }
    if (msg == 0x0046u || msg == 0x0047u) {
        const DWORD *pos = (const DWORD *)lparam;
        put_value(" flags", pos[sizeof(HWND) == 8 ? 8 : 6]);
    }
    /* 手続きに入った時の最後のエラー。次のメッセージまでに何が消すかが分かるように、印を置き直す。 */
    put_value(" error", error);
    put("\r\n");
    SetLastError(0x4d2);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    log_message("owner", msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    (void)hwnd;
    log_message("dialog", msg, wparam, lparam);
    return 0;
}

static void state(const char *label) {
    RECT window;
    put(label);
    put("\r\n");
    put_value("  style", (DWORD)GET_LONG(dialog, GWL_STYLE_INDEX));
    put_value(" ex", (DWORD)GET_LONG(dialog, GWL_EXSTYLE_INDEX));
    put("\r\n");
    GetWindowRect(dialog, &window);
    put_value("  window", (DWORD)window.left);
    put_value(",", (DWORD)window.top);
    put_value(",", (DWORD)window.right);
    put_value(",", (DWORD)window.bottom);
    put("\r\n  parent=");
    put(whose(GetParent(dialog)));
    put(" owned=");
    put(whose(GetWindow(dialog, 4)));
    put(" focus=");
    put(whose(GetFocus()));
    put_value(" child", (DWORD)IsChild(owner, dialog));
    put("\r\n");
}

/* 隠れたダイアログを作り、focused ならボタンへフォーカスを置いて、持ち主の子にする。 */
static void adopt(HINSTANCE instance, int focused) {
    HWND before;
    dialog = CreateDialogIndirectParamA(instance, words, owner, dialog_proc, 0);
    button = GetDlgItem(dialog, 1);
    if (focused)
        SetFocus(button);
    state(focused ? "made with focus" : "made without focus");
    SET_LONG(dialog, GWL_STYLE_INDEX, 0x40000000);
    state("restyled");
    put("reparent\r\n");
    logging = 1;
    SetLastError(0x4d2);
    before = SetParent(dialog, owner);
    logging = 0;
    put("  before=");
    put(whose(before));
    put_value(" error", GetLastError());
    put("\r\n");
    state("reparented");
}

void entry(void) {
    static WNDCLASSA wc;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = CLASS_NAME;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgadopt: start\r\n");
    RegisterClassA(&wc);
    owner = CreateWindowExA(0, CLASS_NAME, "owner", 0x00CF0000u, 10, 20, 320, 200, NULL, NULL, wc.instance, NULL);
    build();
    adopt(wc.instance, 1);
    adopt(wc.instance, 0);
    put("dlgadopt: end\r\n");
    ExitProcess(42);
}
