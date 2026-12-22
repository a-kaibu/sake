/*
 * 中の子がフォーカスを持つ、活性の隠れたダイアログを持ち主にするモーダルのダイアログ (user32 の DialogBoxParamA)。体験版
 * 206195984562 (WinRAR の自己解凍書庫) は、隠れた STARTDLG の中の HTML の部品がフォーカスを持ったまま LICENSEDLG を開く。
 *
 * 外のダイアログの WM_INITDIALOG の中で、子へ SetFocus してから中のダイアログを二度開き、外・中・子が受けた全てのメッセージと
 * フォーカスを順に書く (guest/dlgowner.h)。中のダイアログは WM_INITDIALOG の中で EndDialog して閉じる。
 */
#include "dlgowner.h"

IMPORT HWND WINAPI SetFocus(HWND hwnd);

/* 支援技術の道具が外から送るものと、IME の設定で変わるものは書かない。 */
#define WM_GETOBJECT 0x003Du
#define WM_IME_NOTIFY 0x0282u

static void heard(const char *who, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg != WM_GETOBJECT && msg != WM_IME_NOTIFY) {
        message(who, msg, wparam, lparam);
    }
}

static LRESULT CALLBACK held_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (held != NULL) {
        heard("h", msg, wparam, lparam);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void focused(const char *name) {
    put(name);
    put(" focus=");
    word((DWORD)GetFocus());
    put("\r\n");
}

static LRESULT CALLBACK outer_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (outer == NULL) {
        outer = hwnd;
    }
    heard("o", msg, wparam, lparam);
    if (msg == WM_INITDIALOG) {
        held = CreateWindowExA(0, "SakeHeld", NULL, 0x40000000u, 10, 10, 100, 40, hwnd, NULL, GetModuleHandleA(NULL), NULL);
        SetFocus(held);
        focused("before");
        open("license", "INNERDLG", hwnd);
        focused("after license");
        open("small", "SMALLDLG", hwnd);
        focused("after small");
        EndDialog(hwnd, 7);
        return TRUE;
    }
    return FALSE;
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgheld: start\r\n");
    wc.style = 0;
    wc.proc = held_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeHeld";
    line("class", (DWORD)(RegisterClassA(&wc) != 0));
    outer_dialog(outer_proc);
    put("dlgheld: end\r\n");
    ExitProcess(42);
}
