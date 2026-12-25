/*
 * 見えるダイアログの子ウィンドウに WebBrowser の部品 (guest/website.h) を埋め込み、フォーカスがボタンにある間に、子ウィンドウの
 * WM_DESTROY で部品を閉じて放す。体験版 206195984562 は、説明の部品を WM_INITDIALOG の中で作ってフォーカスをボタンへ移し、
 * 「インストール」を押した後、最初の記録を書くときに部品を閉じる。
 */
#include "website.h"
#include "input.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u

static void away(HWND button) {
    windows("shown");
    asking = FALSE;
    line("destroyed", (DWORD)DestroyWindow(child_window));
    line("focus.kept", (DWORD)(GetFocus() == button));
    windows("destroyed");
    pump(300);
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_INITDIALOG) {
        parent_window = hwnd;
        line("input", take_last_input());
        listening = TRUE;
        place();
        line("show", (DWORD)ShowWindow(child_window, 5));
        asking = FALSE;
        line("focus.moved", (DWORD)(SetFocus(GetDlgItem(hwnd, 1)) != NULL));
        asking = FALSE;
        line("front", (DWORD)SetForegroundWindow(hwnd));
        SetTimer(hwnd, 1, 1500, NULL);
        put("init.end\r\n");
        return 0;
    }
    if (msg == WM_TIMER) {
        KillTimer(hwnd, 1);
        away(GetDlgItem(hwnd, 1));
        line("end", (DWORD)EndDialog(hwnd, 77));
    }
    return 0;
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("webaway: start\r\n");
    closing = TRUE;
    GetSystemMetrics(0);
    line("font", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    prepare();
    line("result", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "AWAYDLG", NULL, dialog_proc, 0));
    OleUninitialize();
    put("webaway: end\r\n");
    ExitProcess(42);
}
