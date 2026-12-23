/*
 * 画面のダイアログを問うゲスト (guest/startdlg.h・guest/richja.c) の共通の部分: 使う関数、ハンドルの名前と、届いたメッセージの書き方。
 */
#ifndef DLGWATCH_H
#define DLGWATCH_H

#include "dlgscreen.h"
#include "input.h"
#include "sakedlg.h"

typedef LRESULT(CALLBACK *DLGPROC)(HWND, UINT, WPARAM, LPARAM);

IMPORT LRESULT WINAPI DialogBoxParamA(HINSTANCE instance, LPCSTR name, HWND owner, DLGPROC proc, LPARAM param);
IMPORT BOOL WINAPI EndDialog(HWND hwnd, LRESULT result);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetWindow(HWND hwnd, UINT cmd);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT HWND WINAPI GetActiveWindow(void);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI SetWindowTextA(HWND hwnd, LPCSTR text);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT HANDLE WINAPI AddFontMemResourceEx(const void *font, DWORD size, void *reserved, DWORD *count);
IMPORT void WINAPI InitCommonControls(void);

#define WM_INITDIALOG 0x0110u
#define WM_COMMAND 0x0111u
#define DM_GETDEFID 0x0400u
#define EM_GETSEL 0x00B0u
#define PBM_SETPOS 0x0402u
#define STM_SETIMAGE 0x0172u
#define MARK 1234u

static HWND dialog;
static HWND host;
static HWND shell;
static int logging;

/* ハンドルかポインタの語の名前。 */
static void word(DWORD value) {
    HWND hwnd = (HWND)value;
    if (hwnd != NULL && hwnd == dialog) {
        put("dlg");
    } else if (hwnd != NULL && hwnd == host) {
        put("host");
    } else if (hwnd != NULL && hwnd == shell) {
        put("shell");
    } else if (value <= 0xFFFFu) {
        put_hex(value);
    } else if (IsWindow(hwnd)) {
        put(GetParent(hwnd) == dialog ? "c" : "inner");
        put_hex((DWORD)GetDlgCtrlID(hwnd));
    } else {
        put("big");
    }
}

/* 道具が外から送る問い、ポインタの動き、IME の有無や最後の入力で変わるものは書かない。 */
static int quiet(UINT msg) {
    return !logging || msg == WM_TIMER || msg == WM_SETCURSOR || msg == WM_NCHITTEST || msg == WM_MOUSEMOVE || msg == 0x00A0u || msg == 0x02A2u ||
           msg == WM_GETICON || msg == 0x003Du || msg == 0x0060u || msg == 0x0128u || msg == 0x0282u || msg >= 0xC000u;
}

static void heard(const char *who, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (quiet(msg)) {
        return;
    }
    put(who);
    put(" ");
    put_hex(msg);
    put(" ");
    word(wparam);
    put(" ");
    if (msg == 0x001Cu) {
        put("thread");
    } else {
        word((DWORD)lparam);
    }
    put(" visible=");
    put_hex((DWORD)IsWindowVisible(hwnd));
    if (msg == WM_WINDOWPOSCHANGING || msg == WM_WINDOWPOSCHANGED) {
        position((const WINDOWPOS *)lparam);
    }
    put("\r\n");
}

#endif
