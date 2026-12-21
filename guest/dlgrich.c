/*
 * プロセスで最初のダイアログの中で RichEdit を作ると、最初の GetSystemMetrics(SM_CXSIZE) の準備が済むこと (最初のダイアログが
 * 最後のエラーを 0 にする準備は riched32.dll の読み込みで済む、guest/dlgfirst.c) (user32 の CreateWindowExA・DialogBoxParamA)。体験版 206195984562 (WinRAR の自己解凍書庫) は
 * STARTDLG の WM_INITDIALOG の中で RichEdit を作る。
 *
 * WM_INITDIALOG の中で RichEdit を作り、GetSystemMetrics(SM_CXSCREEN) と GetSystemMetrics(SM_CXSIZE) の後の最後のエラーを書き、
 * EndDialog の後の WM_CHANGEUISTATE に入るときの最後のエラーを書く。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u
#define WM_CHANGEUISTATE 0x0127u
#define SM_CXSCREEN 0
#define SM_CXSIZE 0x1E
#define MARK 1234u

static void metric(const char *name, int index) {
    SetLastError(MARK);
    GetSystemMetrics(index);
    line(name, GetLastError());
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD entered = GetLastError();
    (void)wparam;
    (void)lparam;
    if (msg == WM_CHANGEUISTATE) {
        line("  uistate.entered", entered);
    }
    if (msg == WM_INITDIALOG) {
        line("  rich", (DWORD)(CreateWindowExA(0, "RichEdit", "", 0x50a10844, 110, 15, 397, 213, hwnd, (HMENU)0x67, GetModuleHandleA(NULL), NULL) != NULL));
        metric("  screen", SM_CXSCREEN);
        metric("  size", SM_CXSIZE);
        EndDialog(hwnd, 9);
        SetLastError(MARK);
        return TRUE;
    }
    return FALSE;
}

static void run(const char *label) {
    put(label);
    put(":\r\n");
    SetLastError(MARK);
    DialogBoxParamA(GetModuleHandleA(NULL), "RICHDLG", NULL, dialog_proc, 0);
    line("  after", GetLastError());
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgrich: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    line("riched32", (DWORD)(LoadLibraryA("riched32.dll") != NULL));
    run("first");
    put("dlgrich: end\r\n");
    ExitProcess(42);
}
