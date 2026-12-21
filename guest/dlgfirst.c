/*
 * プロセスで最初のモーダルのダイアログが最後のエラーを 0 にする所と、最初の GetSystemMetrics(SM_CXSIZE) の準備を済ませない
 * 子の種類 (user32 の DialogBoxParamA)。体験版 206195984562 (WinRAR の自己解凍書庫) は複数のダイアログを続けて開く。
 *
 * ダイアログを順に開き、WM_INITDIALOG の中で最後のエラーを 1234 にして EndDialog し、次の WM_CHANGEUISTATE に入るときの
 * 最後のエラーを書く。最初のダイアログは枠の Static と複数行の Edit を持ち、WM_INITDIALOG の中で RichEdit も作り、FALSE を
 * 返す。続けて押しボタン・像の Static・文字の Static・刻んだ線の Static・読むだけの Edit・一行の Edit のダイアログを開く。最後の
 * ダイアログの中と、閉じた後で GetSystemMetrics(SM_CXSCREEN) と、二度の GetSystemMetrics(SM_CXSIZE) の後の最後のエラーを
 * 書く。コンボボックスは guest/dlgcombo.c、進み具合の棒は guest/oncedialog.c。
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

enum { PLAIN, RICH, METRICS };

static int action;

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
        if (action == RICH) {
            line("  rich", (DWORD)(CreateWindowExA(0, "RichEdit", "", 0x50a10844, 110, 15, 397, 213, hwnd, (HMENU)0x67, GetModuleHandleA(NULL), NULL) != NULL));
        }
        if (action == METRICS) {
            metric("  screen", SM_CXSCREEN);
            metric("  size", SM_CXSIZE);
        }
        EndDialog(hwnd, 9);
        SetLastError(MARK);
        return action != RICH;
    }
    return FALSE;
}

static void run(const char *name, int what) {
    action = what;
    put(name);
    put(":\r\n");
    SetLastError(MARK);
    DialogBoxParamA(GetModuleHandleA(NULL), name, NULL, dialog_proc, 0);
    line("  after", GetLastError());
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgfirst: start\r\n");
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    line("riched32", (DWORD)(LoadLibraryA("riched32.dll") != NULL));
    run("FRAMEDLG", RICH);
    run("BUTTONDLG", PLAIN);
    run("IMAGEDLG", PLAIN);
    run("LABELDLG", PLAIN);
    run("ETCHEDDLG", PLAIN);
    run("READDLG", PLAIN);
    run("LINEDLG", METRICS);
    metric("size.again", SM_CXSIZE);
    put("dlgfirst: end\r\n");
    ExitProcess(42);
}
