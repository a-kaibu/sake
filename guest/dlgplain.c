/*
 * 持ち主の無い、隠れたテンプレートのモーダルのダイアログを見せる形 (user32 の DialogBoxParamA)。7-Zip 24.08 の 7zG.exe は、
 * 展開の途中の窓を、持ち主なしで開き、WM_INITDIALOG で TRUE を返して自分でフォーカスを当てない。
 *
 * 主のスレッドで一つ、次に起こしたスレッドで一つ開き、手続きが受けた全てのメッセージと、見せた後の様式・活性・フォーカス・
 * 前面を書く。
 */
#include "dlgowner.h"

IMPORT HANDLE WINAPI CreateThread(void *attributes, DWORD stack, DWORD(WINAPI *start)(void *), void *param, DWORD flags, DWORD *id);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT HWND WINAPI GetForegroundWindow(void);
IMPORT HWND WINAPI ImmGetDefaultIMEWnd(HWND hwnd);

static LRESULT CALLBACK shown_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (inner == NULL) {
        inner = hwnd;
    }
    /* タスクバーの出すメッセージ (TaskbarButtonCreated、0xC000 からの登録した番号) は、エクスプローラーの都合で届く時が変わるので書かない。 */
    if (msg >= 0xC000u) {
        return FALSE;
    }
    /* ポインタの位置で来たり来なかったりするメッセージ (WM_SETCURSOR・WM_NCHITTEST・マウス・WM_GETICON) は書かない。 */
    if (msg == 0x20u || msg == 0x84u || msg == 0x7Fu || msg == 0xA0u || msg == 0x200u || msg == 0x2A2u || msg == 0x2A3u) {
        return FALSE;
    }
    /* WM_ACTIVATEAPP の lParam はスレッドの番号。 */
    message("i", msg, wparam, msg == 0x1Cu ? 0 : lparam);
    if (msg == 0x46u) {
        /* 後ろに置くウィンドウが、このスレッドの既定の IME のウィンドウか。 */
        line("after.ime", (DWORD)(((const HWND *)lparam)[1] == ImmGetDefaultIMEWnd(hwnd)));
    }
    if (msg == WM_INITDIALOG) {
        SetTimer(hwnd, 1, 500, NULL);
        return TRUE;
    }
    if (msg == WM_TIMER) {
        KillTimer(hwnd, 1);
        describe(hwnd);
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

static void open_shown(const char *label) {
    LRESULT got;
    inner = NULL;
    put(label);
    put(": open\r\n");
    SetLastError(MARK);
    got = DialogBoxParamA(GetModuleHandleA(NULL), "SMALLDLG", NULL, shown_proc, 0);
    line("result", (DWORD)got);
    line("error", GetLastError());
    put("focus=");
    word((DWORD)GetFocus());
    put(" active=");
    word((DWORD)GetActiveWindow());
    put("\r\n");
}

static DWORD WINAPI worker(void *param) {
    (void)param;
    open_shown("thread");
    return 0;
}

void entry(void) {
    DWORD fonts = 0;
    HANDLE thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgplain: start\r\n");
    GetSystemMetrics(0);
    InitCommonControls();
    line("font.added", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    open_shown("main");
    thread = CreateThread(NULL, 0, worker, NULL, 0, NULL);
    WaitForSingleObject(thread, 0xFFFFFFFFu);
    put("dlgplain: exit\r\n");
    ExitProcess(42);
}
