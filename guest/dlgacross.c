/*
 * 別のスレッドの隠れたダイアログを持ち主にするモーダルのダイアログ (user32 の DialogBoxParamA の hWndParent)。7-Zip 24.08 の
 * 7zG.exe は、展開の途中の窓を、主のスレッドの隠れたダイアログを持ち主にして別のスレッドで開く。
 *
 * 外のダイアログの WM_INITDIALOG の中でスレッドを起こし、そのスレッドが SMALLDLG を外を持ち主にして開く。主のスレッドは
 * その間メッセージを回す。二つの手続きが受けた全てのメッセージ・持ち主と中のダイアログの有効・親・持ち主・答え・最後の
 * エラーを順に書く。
 */
#include "dlgowner.h"

#define WM_APP_DONE 0x8001u

IMPORT HANDLE WINAPI CreateThread(void *attributes, DWORD stack, DWORD(WINAPI *start)(void *), void *param, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT int WINAPI GetMessageA(MSG *msg, HWND hwnd, UINT first, UINT last);
IMPORT LRESULT WINAPI DispatchMessageA(const MSG *msg);
IMPORT BOOL WINAPI PostMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetForegroundWindow(void);

/* 見せた後で閉じるダイアログ: 持ち主が別のスレッドのときの表示・活性・フォーカスの順を書く。 */
static LRESULT CALLBACK shown_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (inner == NULL) {
        inner = hwnd;
    }
    /* ポインタの位置で来たり来なかったりするメッセージ (WM_SETCURSOR・WM_NCHITTEST・マウス・WM_GETICON) は書かない。 */
    if (msg == 0x20u || msg == 0x84u || msg == 0x7Fu || msg == 0xA0u || msg == 0x200u || msg == 0x2A2u || msg == 0x2A3u) {
        return FALSE;
    }
    /* WM_ACTIVATEAPP の lParam はスレッドの番号。 */
    message("i", msg, wparam, msg == 0x1Cu ? 0 : lparam);
    if (msg == WM_INITDIALOG) {
        SetTimer(hwnd, 1, 500, NULL);
        return TRUE;
    }
    if (msg == WM_TIMER) {
        KillTimer(hwnd, 1);
        describe(hwnd);
        line("visible.outer", (DWORD)IsWindowVisible(outer));
        put("active=");
        word((DWORD)GetActiveWindow());
        put(" foreground=");
        word((DWORD)GetForegroundWindow());
        put("\r\n");
        SetLastError(MARK);
        line("end", (DWORD)EndDialog(hwnd, 2));
        line("end.error", GetLastError());
        return TRUE;
    }
    return FALSE;
}

static void open_shown(void) {
    LRESULT got;
    inner = NULL;
    put("shown: open\r\n");
    SetLastError(MARK);
    got = DialogBoxParamA(GetModuleHandleA(NULL), "SMALLDLG", outer, shown_proc, 0);
    line("shown.result", (DWORD)got);
    line("shown.error", GetLastError());
    put("shown.focus=");
    word((DWORD)GetFocus());
    put(" active=");
    word((DWORD)GetActiveWindow());
    put("\r\n");
}

static DWORD WINAPI worker(void *param) {
    (void)param;
    open("across", "SMALLDLG", outer);
    open_shown();
    PostMessageA(outer, WM_APP_DONE, 0, 0);
    return 0;
}

static LRESULT CALLBACK outer_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (outer == NULL) {
        outer = hwnd;
    }
    message("o", msg, wparam, lparam);
    if (msg == WM_INITDIALOG) {
        MSG got;
        HANDLE thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
        while (GetMessageA(&got, NULL, 0, 0) > 0 && got.message != WM_APP_DONE) {
            DispatchMessageA(&got);
        }
        WaitForSingleObject(thread, 0xFFFFFFFFu);
        put("joined enabled=");
        put_hex((DWORD)IsWindowEnabled(outer));
        put("\r\n");
        EndDialog(hwnd, 7);
        return TRUE;
    }
    return FALSE;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgacross: start\r\n");
    outer_dialog(outer_proc);
    put("dlgacross: exit\r\n");
    ExitProcess(42);
}
