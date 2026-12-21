/*
 * モーダルのダイアログの、WM_INITDIALOG の答えの後の最後のエラー (user32 の DialogBoxParamA)。体験版 206195984562 (WinRAR の
 * 自己解凍書庫) の LICENSEDLG は最初の WS_TABSTOP の子が読むだけの複数行の Edit で、手続きは TRUE を返して閉じる。
 *
 * Edit の様式ごと (複数行・読むだけの複数行・読むだけの一行・送りの無い読むだけの複数行) に、WM_INITDIALOG の中で最後の
 * エラーを 1234 にして EndDialog し、次の WM_CHANGEUISTATE に入るときの最後のエラーを書く。同じ様式を二度開き、
 * FALSE を返すとき・Edit へ先に EM_EXLIMITTEXT か EM_SETBKGNDCOLOR を送ったときも問う。
 */
#include "out.h"
#include "user.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT void WINAPI InitCommonControls(void);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);

#define WM_INITDIALOG 0x0110u
#define WM_CHANGEUISTATE 0x0127u
#define EM_EXLIMITTEXT 0x0435u
#define EM_SETBKGNDCOLOR 0x0443u
#define MARK 1234u

static LRESULT answer;
static UINT before;

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD entered = GetLastError();
    (void)wparam;
    (void)lparam;
    if (msg == WM_CHANGEUISTATE) {
        put(" after=");
        put_hex(entered);
    }
    if (msg == WM_INITDIALOG) {
        if (before != 0) {
            SendMessageA(GetDlgItem(hwnd, 101), before, 0, 0x10000);
        }
        EndDialog(hwnd, 9);
        SetLastError(MARK);
        return answer;
    }
    return FALSE;
}

static void run(const char *label, const char *name, LRESULT returned, UINT message) {
    answer = returned;
    before = message;
    put(label);
    SetLastError(MARK);
    DialogBoxParamA(GetModuleHandleA(NULL), name, NULL, dialog_proc, 0);
    put("\r\n");
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgedit: start\r\n");
    GetSystemMetrics(0);
    InitCommonControls();
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    run("plain", "PLAINDLG", TRUE, 0);
    run("plain.again", "PLAINDLG", TRUE, 0);
    run("plain.limit", "PLAINDLG", TRUE, EM_EXLIMITTEXT);
    run("read.false", "READDLG", FALSE, 0);
    run("read", "READDLG", TRUE, 0);
    run("read.again", "READDLG", TRUE, 0);
    run("read.limit", "READDLG", TRUE, EM_EXLIMITTEXT);
    run("read.background", "READDLG", TRUE, EM_SETBKGNDCOLOR);
    run("readline", "READLINEDLG", TRUE, 0);
    run("readup", "READUPDLG", TRUE, 0);
    run("readup.again", "READUPDLG", TRUE, 0);
    run("plain.last", "PLAINDLG", TRUE, 0);
    put("dlgedit: end\r\n");
    ExitProcess(42);
}
