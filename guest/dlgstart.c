/*
 * WM_INITDIALOG の中で孫のウィンドウがフォーカスを得た (隠れたまま活性になった) 後で見せるモーダルのダイアログの、メッセージの順と絵
 * (user32 の DialogBoxParamA)。体験版 206195984562 (WinRAR の自己解凍書庫) の STARTDLG は、説明の HTML の部品がフォーカスを持ったまま見える。
 * 見せる前に前面にしておく。
 *
 * メッセージの列が空になる度 (WM_TIMER) に次の一つを行う: 描いた画素を読む、進み具合を変えて読む、文字を替えて読む、ボタン 1 を押して離す。
 */
#include "startdlg.h"

static int stage;

static void idle(void) {
    stage++;
    put("idle ");
    put_hex((DWORD)stage);
    put("\r\n");
    if (stage == 1) {
        state("shown");
        pixels(dialog, "shown");
    } else if (stage == 2) {
        line("progress", (DWORD)SendMessageA(GetDlgItem(dialog, 104), PBM_SETPOS, 40, 0));
        pixels(dialog, "progress.now");
    } else if (stage == 3) {
        pixels(dialog, "progress");
        SetWindowTextA(GetDlgItem(dialog, 102), "Other");
        SetWindowTextA(GetDlgItem(dialog, 101), "D:\\sake");
        state("text");
    } else if (stage == 4) {
        pixels(dialog, "text");
        button(WM_LBUTTONDOWN);
    } else if (stage == 5) {
        state("down");
        pixels(dialog, "down");
        button(WM_LBUTTONUP);
    }
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    dialog = hwnd;
    if (msg == WM_TIMER) {
        idle();
        return 0;
    }
    heard("dlg", hwnd, msg, wparam, lparam);
    if (msg == WM_INITDIALOG) {
        prepare();
        state("prepared");
        SetTimer(hwnd, 1, 200, NULL);
        put("init.end\r\n");
        return 1;
    }
    if (msg == WM_COMMAND && wparam == 1u) {
        line("end", (DWORD)EndDialog(hwnd, 77));
        return 1;
    }
    return 0;
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dlgstart: start\r\n");
    GetSystemMetrics(0);
    InitCommonControls();
    line("host", (DWORD)(register_class("SakeHost", host_proc, (HBRUSH)6) != 0));
    line("shell", (DWORD)(register_class("SakeShell", shell_proc, NULL) != 0));
    line("font", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    SetCursorPos(5, 5);
    logging = 1;
    line("result", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "STARTDLG", NULL, dialog_proc, 0));
    put("dlgstart: end\r\n");
    ExitProcess(42);
}
