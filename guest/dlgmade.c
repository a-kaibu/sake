/*
 * 活性のダイアログを持ち主の子にした後で、WM_INITDIALOG に TRUE を返す次の隠れたダイアログを作るゲスト (user32。Notepad++ は
 * 入れ子の板にしたダイアログが活性のまま、次の板のダイアログを作る)。
 *
 * 作る間にダイアログと持ち主が受けるメッセージ、後の活性とフォーカス、最後のエラーを書く。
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
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI SetParent(HWND child, HWND parent);
IMPORT HWND WINAPI GetDesktopWindow(void);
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

#define CLASS_NAME "SakeDlgMade"
#define GWL_STYLE_INDEX (-16)

typedef unsigned short WORD;

static WORD words[128];
static DWORD used;
static HWND owner, dialog, button, second, second_button;
static int logging, asking;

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
    if (hwnd == second)
        return "second";
    if (hwnd == second_button)
        return "second button";
    return hwnd == button ? "button" : "other";
}

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void log_message(const char *who, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (!logging)
        return;
    put("  ");
    put(who);
    put_value(" msg", msg);
    /* WM_SETFOCUS と WM_KILLFOCUS の WPARAM は相手のウィンドウ。 */
    if (msg == 0x0110u) {
        put(" focus=");
        put(whose((HWND)wparam));
    } else if (msg == 0x0006u) {
        put_value(" wparam", (DWORD)wparam);
        put(" other=");
        put(whose((HWND)lparam));
    } else if (msg == 0x0086u) {
        put_value(" wparam", (DWORD)wparam);
        put(" other=");
        put(whose((HWND)lparam));
    } else if (msg == 0x0007u || msg == 0x0008u) {
        put(" other=");
        put(whose((HWND)wparam));
    } else {
        put_value(" wparam", (DWORD)wparam);
    }
    if (msg == 0x0046u || msg == 0x0047u) {
        const DWORD *pos = (const DWORD *)lparam;
        put(" after=");
        put(whose(((const HWND *)lparam)[1]));
        put_value(" flags", pos[sizeof(HWND) == 8 ? 8 : 6]);
    }
    put("\r\n");
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    log_message("owner", msg, wparam, lparam);
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    log_message(dialog != NULL && hwnd != dialog ? "second" : "dialog", msg, wparam, lparam);
    return asking && msg == 0x0110u;
}

static void state(const char *label) {
    put(label);
    put("\r\n  active=");
    put(whose(GetActiveWindow()));
    put(" focus=");
    put(whose(GetFocus()));
    put("\r\n");
}

void entry(void) {
    static WNDCLASSA wc;
    wc.proc = proc;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = CLASS_NAME;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgmade: start\r\n");
    RegisterClassA(&wc);
    owner = CreateWindowExA(0, CLASS_NAME, "owner", 0x00CF0000u, 10, 20, 320, 200, NULL, NULL, wc.instance, NULL);
    build();
    dialog = CreateDialogIndirectParamA(wc.instance, words, owner, dialog_proc, 0);
    button = GetDlgItem(dialog, 1);
    SetFocus(button);
    state("made");
    SET_LONG(dialog, GWL_STYLE_INDEX, 0x40000000);
    SetParent(dialog, owner);
    state("adopted");
    put("make the second with the focus asked\r\n");
    asking = 1;
    logging = 1;
    SetLastError(0x4d2);
    second = CreateDialogIndirectParamA(wc.instance, words, owner, dialog_proc, 0);
    put_value("  error", GetLastError());
    put("\r\n");
    logging = 0;
    second_button = GetDlgItem(second, 1);
    state("second made");
    put("focus the first button\r\n");
    logging = 1;
    SetFocus(button);
    logging = 0;
    state("focused the first");
    put("dlgmade: end\r\n");
    ExitProcess(42);
}
