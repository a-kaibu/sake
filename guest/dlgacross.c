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

static DWORD WINAPI worker(void *param) {
    (void)param;
    open("across", "SMALLDLG", outer);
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
        HANDLE thread;
        /* 作ったときに投函された知らせを先に取り出し、二つのスレッドの書く順を一つにする。 */
        while (PeekMessageA(&got, NULL, 0, 0, PM_REMOVE)) {
            DispatchMessageA(&got);
        }
        thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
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
