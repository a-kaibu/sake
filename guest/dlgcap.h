/* プロセスで最初のダイアログと、プロセスで最初に題名の欄に触る呼び出しと、最初の活性化が、互いの「一度だけ最後のエラーを 0 にする」準備を
 * 済ませるかを問うゲスト (dlgcapfirst・capdlgfirst・focusdlgfirst) の共通の部分。順序ごとに新しいプロセスで測る。 */
#ifndef SAKE_GUEST_DLGCAP_H
#define SAKE_GUEST_DLGCAP_H

#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u
#define WM_CHANGEUISTATE 0x0127u
#define MARK 1234u

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD entered = GetLastError();
    (void)wparam;
    (void)lparam;
    if (msg == WM_CHANGEUISTATE) {
        line("dialog.uistate.entered", entered);
    }
    if (msg == WM_INITDIALOG) {
        EndDialog(hwnd, 9);
        SetLastError(MARK);
        return TRUE;
    }
    return FALSE;
}

static void prepare(void) {
    DWORD fonts = 0;
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = (HBRUSH)6;
    wc.menu_name = NULL;
    wc.class_name = "SakeDlgCap";
    line("class", (DWORD)(RegisterClassA(&wc) != 0));
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
}

static void dialog(void) {
    SetLastError(MARK);
    line("dialog", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "SMALLDLG", NULL, dialog_proc, 0));
}

static HWND popup(DWORD style) {
    return CreateWindowExA(0, "SakeDlgCap", "popup", style, 100, 60, 300, 200, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

/* 隠れたポップアップの枠を計算し直す。 */
static void caption(void) {
    HWND hwnd = popup(0x80C00000u);
    SetLastError(MARK);
    line("caption", (DWORD)SetWindowPos(hwnd, NULL, 0, 0, 0, 0, 0x37u));
    line("caption.error", GetLastError());
}

#endif
