/*
 * x64 のアプリがメモリのダイアログのひな形からダイアログを作り (DialogBoxIndirectParamA・CreateDialogIndirectParamW)、
 * 64 ビットの手続きが受ける WM_INITDIALOG の lParam、DWLP_MSGRESULT・DWLP_DLGPROC・DWLP_USER の置き場、
 * クラスの窓の追加の大きさ、EndDialog の 64 ビットの答えを測る縦断シナリオ。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。出力には、実行のたびに変わる値 (ハンドル、番地) を含めない。
 */
#include "out.h"

typedef void *HWND;
typedef unsigned long long WPARAM;
typedef long long LPARAM;
typedef long long INT_PTR;
typedef INT_PTR(WINAPI *DLGPROC)(HWND, unsigned int, WPARAM, LPARAM);

IMPORT void *WINAPI GetModuleHandleA(const char *name);
IMPORT INT_PTR WINAPI DialogBoxIndirectParamA(void *instance, const void *dialog, HWND parent, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI CreateDialogIndirectParamW(void *instance, const void *dialog, HWND parent, DLGPROC proc, LPARAM param);
IMPORT INT_PTR WINAPI DialogBoxIndirectParamW(void *instance, const void *dialog, HWND parent, DLGPROC proc, LPARAM param);
IMPORT INT_PTR WINAPI DialogBoxParamA(void *instance, const char *name, HWND parent, DLGPROC proc, LPARAM param);
IMPORT INT_PTR WINAPI DialogBoxParamW(void *instance, const unsigned short *name, HWND parent, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI CreateDialogParamA(void *instance, const char *name, HWND parent, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI CreateDialogParamW(void *instance, const unsigned short *name, HWND parent, DLGPROC proc, LPARAM param);
IMPORT HWND WINAPI CreateDialogIndirectParamA(void *instance, const void *dialog, HWND parent, DLGPROC proc, LPARAM param);
IMPORT LPARAM WINAPI DefDlgProcW(HWND hwnd, unsigned int msg, WPARAM wparam, LPARAM lparam);
IMPORT BOOL WINAPI EndDialog(HWND dialog, INT_PTR result);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT LPARAM WINAPI SendMessageA(HWND hwnd, unsigned int msg, WPARAM wparam, LPARAM lparam);
IMPORT LPARAM WINAPI SetWindowLongPtrA(HWND hwnd, int index, LPARAM value);
IMPORT LPARAM WINAPI GetWindowLongPtrA(HWND hwnd, int index);
IMPORT LPARAM WINAPI DefDlgProcA(HWND hwnd, unsigned int msg, WPARAM wparam, LPARAM lparam);

enum { WM_INITDIALOG = 0x110, WM_CTLCOLORDLG = 0x136, WM_USER = 0x400, WM_DESTROY = 2, DM_GETDEFID = 0x400, GCL_CBWNDEXTRA = -18 };

/* DLGTEMPLATE: WS_POPUP の見えないダイアログと、WS_TABSTOP のボタン (guest/x64dlgproc.rc の EMPTY と同じ形)。 */
static const unsigned short TEMPLATE[] __attribute__((aligned(4))) = {
    0, 0x8000, 0, 0, 1, 0, 0, 100, 50, 0, 0, 0,
    0, 0x5001, 0, 0, 10, 10, 40, 14, 5, 0xFFFF, 0x0080, 0, 0};

/* 64 ビットの値を上下の 2 語で書く。 */
static void wide(const char *name, unsigned long long value) {
    put(name);
    put("=");
    put_hex((DWORD)(value >> 32));
    put(" ");
    put_hex((DWORD)value);
    put("\r\n");
}

static unsigned int seen[64];
static int seen_count;

static INT_PTR WINAPI modal(HWND hwnd, unsigned int msg, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    if (seen_count < 64) {
        seen[seen_count++] = msg;
    }
    if (msg == WM_INITDIALOG) {
        wide("init.lparam", (unsigned long long)lparam);
        wide("init.msgresult", (unsigned long long)GetWindowLongPtrA(hwnd, 0));
        line("init.dlgproc.is", GetWindowLongPtrA(hwnd, 8) == (LPARAM)modal);
        wide("init.user", (unsigned long long)GetWindowLongPtrA(hwnd, 16));
        wide("user.old", (unsigned long long)SetWindowLongPtrA(hwnd, 16, 0x1122334455667788LL));
        wide("user.new", (unsigned long long)GetWindowLongPtrA(hwnd, 16));
        line("end", (DWORD)EndDialog(hwnd, 0x123456789abcdefLL));
        return 1;
    }
    return 0;
}

static INT_PTR WINAPI modeless(HWND hwnd, unsigned int msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_INITDIALOG) {
        wide("modeless.lparam", (unsigned long long)lparam);
        return 0;
    }
    if (msg == WM_USER + 1) {
        wide("user.wparam", wparam);
        wide("user.lparam", (unsigned long long)lparam);
        SetWindowLongPtrA(hwnd, 0, 0x0fedcba987654321LL);
        return 1;
    }
    if (msg == WM_USER + 2) {
        SetWindowLongPtrA(hwnd, 0, 0x0fedcba987654321LL);
        return 0;
    }
    if (msg == WM_CTLCOLORDLG) {
        return (INT_PTR)0x1234567890LL;
    }
    return 0;
}

static INT_PTR WINAPI quick(HWND hwnd, unsigned int msg, WPARAM wparam, LPARAM lparam) {
    (void)wparam;
    if (msg == WM_INITDIALOG) {
        wide("quick.lparam", (unsigned long long)lparam);
        EndDialog(hwnd, lparam);
        return 1;
    }
    return 0;
}

static const unsigned short NAME[] = {'E', 'M', 'P', 'T', 'Y', 0};

/* 残りの作る関数。 */
static void others(void *instance) {
    HWND dialog;
    wide("param.a", (unsigned long long)DialogBoxParamA(instance, "EMPTY", NULL, quick, -2));
    wide("param.w", (unsigned long long)DialogBoxParamW(instance, NAME, NULL, quick, 0x12345));
    wide("indirect.w", (unsigned long long)DialogBoxIndirectParamW(instance, TEMPLATE, NULL, quick, -3));
    dialog = CreateDialogParamA(instance, "EMPTY", NULL, modeless, 0x100000001LL);
    line("made.a", dialog != NULL);
    wide("def.w", (unsigned long long)DefDlgProcW(dialog, WM_USER + 3, 0, 0));
    DestroyWindow(dialog);
    dialog = CreateDialogParamW(instance, NAME, NULL, modeless, 2);
    line("made.w", dialog != NULL);
    DestroyWindow(dialog);
    dialog = CreateDialogIndirectParamA(instance, TEMPLATE, NULL, modeless, 3);
    line("made.indirect", dialog != NULL);
    DestroyWindow(dialog);
}

void entry(void) {
    int at;
    void *instance;
    HWND dialog;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    instance = GetModuleHandleA(NULL);
    wide("modal", (unsigned long long)DialogBoxIndirectParamA(instance, TEMPLATE, NULL, modal, 0x7766554433221100LL));
    for (at = 0; at < seen_count; at++) {
        line("seen", seen[at]);
    }
    dialog = CreateDialogIndirectParamW(instance, TEMPLATE, NULL, modeless, (LPARAM)0x8899aabbccddeeffULL);
    line("modeless.made", dialog != NULL);
    wide("send.true", (unsigned long long)SendMessageA(dialog, WM_USER + 1, 0x1111222233334444ULL, 0x5555666677778888LL));
    wide("send.false", (unsigned long long)SendMessageA(dialog, WM_USER + 2, 0, 0));
    wide("send.color", (unsigned long long)SendMessageA(dialog, WM_CTLCOLORDLG, 0, 0));
    wide("msgresult", (unsigned long long)GetWindowLongPtrA(dialog, 0));
    wide("defid", (unsigned long long)SendMessageA(dialog, DM_GETDEFID, 0, 0));
    wide("def", (unsigned long long)DefDlgProcA(dialog, WM_USER + 1, 0, 0));
    line("destroy", (DWORD)DestroyWindow(dialog));
    others(instance);
    ExitProcess(42);
}
