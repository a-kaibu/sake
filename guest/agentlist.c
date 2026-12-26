/*
 * エージェントの試験のアプリ (`sake agent` の画面の木): 下に一覧のある欄と閉じるボタンのあるダイアログ。ボタンを押すと終わる。
 *
 * 人 (かエージェント) が読むのを待つので、Windows 実機の golden は持たない。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI CreateDialogParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u
#define WM_COMMAND 0x0111u
#define CB_ADDSTRING 0x0143u
#define CB_SETCURSEL 0x014Eu
#define ID_CLOSE 1
#define ID_COMBO 102

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    static const char *colors[] = {"Red", "Green", "Blue"};
    int i;
    (void)lparam;
    if (msg == WM_INITDIALOG) {
        for (i = 0; i < 3; i++) {
            SendMessageA(GetDlgItem(hwnd, ID_COMBO), CB_ADDSTRING, 0, (LPARAM)colors[i]);
        }
        SendMessageA(GetDlgItem(hwnd, ID_COMBO), CB_SETCURSEL, 1, 0);
        return TRUE;
    }
    if (msg == WM_COMMAND && (wparam & 0xFFFFu) == ID_CLOSE) {
        put("close\r\n");
        DestroyWindow(hwnd);
        return TRUE;
    }
    if (msg == WM_DESTROY) {
        PostQuitMessage(0);
    }
    return FALSE;
}

void entry(void) {
    DWORD fonts = 0;
    HWND dialog;
    MSG msg;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts);
    dialog = CreateDialogParamA(GetModuleHandleA(NULL), "LISTDLG", NULL, proc, 0);
    ShowWindow(dialog, 10); /* SW_SHOWDEFAULT */
    while (GetMessageA(&msg, NULL, 0, 0) > 0) {
        DispatchMessageA(&msg);
    }
    ExitProcess(42);
}
