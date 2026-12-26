/*
 * 子のダイアログ (WS_CHILD のテンプレートの CreateDialogParamA) を問うゲスト。
 *
 * 隠れた親のウィンドウの下にテンプレートから子のダイアログを作って、ダイアログの手続きと親の手続きが受けるメッセージの順、
 * 作った後の窓の様式と親の中の矩形、DestroyWindow の後の状態を書く。書体は guest/sakedlg.h の試験の書体。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT HWND WINAPI CreateDialogParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u
#define MARK 1234u

static HWND dialog;
static HWND owner_window;
static int init_answer;
static int logged;

/* ハンドルかポインタの語の名前: ダイアログ・子 (c<番号>)・0・値の小さい語はそのまま・それ以外は big。 */
static void word(DWORD value) {
    HWND hwnd = (HWND)value;
    if (value == 0) {
        put("0");
    } else if (dialog != NULL && hwnd == dialog) {
        put("dlg");
    } else if (owner_window != NULL && hwnd == owner_window) {
        put("own");
    } else if (dialog != NULL && value > 0xFFFFu && IsWindow(hwnd) && GetParent(hwnd) == dialog) {
        put("c");
        put_hex((DWORD)GetDlgCtrlID(hwnd));
    } else if (value >= 0xC000u && value <= 0xFFFFu) {
        put("reg");
    } else if (value <= 0xFFFFu) {
        put_hex(value);
    } else {
        put("big");
    }
}

static void rect(const char *label, const RECT *r) {
    put(label);
    put_hex((DWORD)r->left);
    put(",");
    put_hex((DWORD)r->top);
    put(",");
    put_hex((DWORD)r->right);
    put(",");
    put_hex((DWORD)r->bottom);
}

static void state(const char *label, HWND hwnd) {
    put(label);
    put(".window=");
    put_hex((DWORD)IsWindow(hwnd));
    put(" visible=");
    put_hex((DWORD)(IsWindow(hwnd) && IsWindowVisible(hwnd)));
    put(" focus=");
    word((DWORD)GetFocus());
    put(" active=");
    word((DWORD)GetActiveWindow());
    put(" parent=");
    word(IsWindow(hwnd) ? (DWORD)GetParent(hwnd) : 0);
    put("\r\n");
    if (IsWindow(hwnd)) {
        RECT outer;
        RECT client;
        RECT base;
        GetWindowRect(hwnd, &outer);
        GetWindowRect(owner_window, &base);
        GetClientRect(hwnd, &client);
        outer.left -= base.left;
        outer.top -= base.top;
        outer.right -= base.left;
        outer.bottom -= base.top;
        put(label);
        put(".style=");
        put_hex((DWORD)GetWindowLongA(hwnd, -16));
        put(" ex=");
        put_hex((DWORD)GetWindowLongA(hwnd, -20));
        rect(" outer=", &outer);
        rect(" client=", &client);
        put("\r\n");
    }
}

static LRESULT CALLBACK owner_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (dialog != NULL && msg != 0x7Fu && msg != 0x3Du && msg != 0x128u && logged < 200) {
        logged++;
        put("  own ");
        put_hex(msg);
        put(" ");
        word(wparam);
        put(" ");
        if (msg == 0x1Cu) {
            put("thread");
        } else {
            word((DWORD)lparam);
        }
        if (msg == 0x46u || msg == 0x47u) {
            const DWORD *pos = (const DWORD *)lparam;
            put(" flags=");
            put_hex(pos[6]);
        }
        put("\r\n");
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (dialog == NULL) {
        dialog = hwnd;
    }
    /* WM_GETICON と WM_GETOBJECT は他のプロセス (シェルとアクセシビリティ) が送るもので、実機の回ごとに数が変わる。
     * WM_UPDATEUISTATE は最後の入力がキーボードかで出たり出なかったりする。 */
    if (msg != 0x7Fu && msg != 0x3Du && msg != 0x128u && logged < 200) {
        logged++;
        put("  msg ");
        if (msg >= 0xC000u && msg <= 0xFFFFu) {
            put("registered");
        } else {
            put_hex(msg);
        }
        put(" ");
        word(wparam);
        put(" ");
        /* WM_ACTIVATEAPP の lParam は前面のアプリのスレッドの番号で、回ごとに違う。 */
        if (msg == 0x1Cu) {
            put("thread");
        } else {
            word((DWORD)lparam);
        }
        if (msg == 0x46u || msg == 0x47u) {
            const DWORD *pos = (const DWORD *)lparam;
            put(" flags=");
            put_hex(pos[6]);
        }
        put("\r\n");
    }
    if (msg == WM_INITDIALOG) {
        put("  init.param=");
        put_hex((DWORD)lparam);
        put("\r\n");
        return init_answer;
    }
    return FALSE;
}

static void create(const char *label, const char *name, int answer) {
    HWND got;
    DWORD error;
    put(label);
    put(":\r\n");
    dialog = NULL;
    init_answer = answer;
    logged = 0;
    SetLastError(MARK);
    got = CreateDialogParamA(GetModuleHandleA(NULL), name, owner_window, proc, 0x1234);
    error = GetLastError();
    put(label);
    put(".result=");
    word((DWORD)got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (got == NULL) {
        return;
    }
    state(label, got);
    line("  destroy", (DWORD)DestroyWindow(got));
    state(label, got);
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgtemplatechild: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    {
        WNDCLASSA wc;
        wc.style = 0;
        wc.proc = owner_proc;
        wc.class_extra = 0;
        wc.window_extra = 0;
        wc.instance = GetModuleHandleA(NULL);
        wc.icon = NULL;
        wc.cursor = NULL;
        wc.background = NULL;
        wc.menu_name = NULL;
        wc.class_name = "SakeOwner";
        line("class", (DWORD)(RegisterClassA(&wc) != 0));
        owner_window = CreateWindowExA(0, "SakeOwner", "owner", WS_POPUP, 40, 50, 300, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
    }
    create("control", "CONTROLDLG", TRUE);
    create("control.false", "CONTROLDLG", FALSE);
    create("control.visible", "VISIBLEDLG", TRUE);
    create("plain", "PLAINDLG", TRUE);
    put("dlgtemplatechild: end\r\n");
    ExitProcess(42);
}
