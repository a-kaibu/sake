/*
 * 見えるダイアログの中の RichEdit 1.0 が、日本語の書体 (MS PGothic 9 ポイント、文字の組 128) で一行の記録を描く所・行の高さ・キャレットの
 * 画素。体験版 206195984562 (WinRAR の自己解凍書庫) は日本語の書体のダイアログの RichEdit に、解凍の記録を日本語で足す。
 *
 * guest/sfxpress.c と同じく、隠した RichEdit にフォーカスを当ててから見せ、空にし、末尾に一行と改行を足す。その直後と、メッセージを全て
 * 取り出した後の画素を書く。文字の並びも EM_POSFROMCHAR で書く。描き終えた RichEdit にもう一行足した画素も書く。
 */
#include "dlgwatch.h"
#include "richlog.h"

IMPORT HINSTANCE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HGDIOBJ WINAPI CreateFontA(int height, int width, int escapement, int orientation, int weight, DWORD italic, DWORD underline, DWORD strike_out, DWORD charset, DWORD out_precision, DWORD clip_precision, DWORD quality, DWORD pitch, LPCSTR face);

#define EM_POSFROMCHAR 0x00D6u

/* 「いたずら体験版2\bgm.fpk を解凍しています」。 */
static const char LINE[] = "\x82\xa2\x82\xbd\x82\xb8\x82\xe7\x91\xcc\x8c\xb1\x94\xc5\x32\\bgm.fpk \x82\xf0\x89\xf0\x93\x80\x82\xb5\x82\xc4\x82\xa2\x82\xdc\x82\xb7";
/* 「いたずら体験版2\data.fpk を解凍しています」。 */
static const char NEXT[] = "\x82\xa2\x82\xbd\x82\xb8\x82\xe7\x91\xcc\x8c\xb1\x94\xc5\x32\\data.fpk \x82\xf0\x89\xf0\x93\x80\x82\xb5\x82\xc4\x82\xa2\x82\xdc\x82\xb7";

static void positions(void) {
    DWORD length = (DWORD)SendMessageA(rich, 0x000Eu, 0, 0);
    DWORD i;
    line("length", length);
    line("selected", (DWORD)SendMessageA(rich, EM_GETSEL, 0, 0));
    for (i = 0; i <= length; i++) {
        POINT at = {-1, -1};
        DWORD answer = (DWORD)SendMessageA(rich, EM_POSFROMCHAR, (WPARAM)&at, (LPARAM)i);
        put_hex(i);
        put(" ");
        put_hex(answer);
        put(" ");
        put_hex((DWORD)at.x);
        put(",");
        put_hex((DWORD)at.y);
        put("\r\n");
    }
}

static void logged(void) {
    put("focus.was=");
    word((DWORD)SetFocus(rich));
    put("\r\n");
    line("show", (DWORD)ShowWindow(rich, 5));
    send("all", rich, EM_SETSEL, 0, -1);
    send("clear", rich, EM_REPLACESEL, 0, (LPARAM)"");
    add_line(LINE);
    pixels(dialog, "added");
    pump();
    pixels(dialog, "painted");
    positions();
    add_line(NEXT);
    pixels(dialog, "next.added");
    pump();
    pixels(dialog, "next.painted");
    screen_rect("rect", rich);
}

static LRESULT CALLBACK dialog_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    dialog = hwnd;
    if (msg == WM_TIMER) {
        KillTimer(hwnd, 1);
        logged();
        line("end", (DWORD)EndDialog(hwnd, 77));
        return 0;
    }
    heard("dlg", hwnd, msg, wparam, lparam);
    if (msg == WM_INITDIALOG) {
        HGDIOBJ font = CreateFontA(-12, 0, 0, 0, 400, 0, 0, 0, 128, 0, 0, 0, 0, "MS PGothic");
        rich = CreateWindowExA(0, "RichEdit", "", 0x50a10844u, 10, 10, 463, 100, hwnd, (HMENU)103, GetModuleHandleA(NULL), NULL);
        SendMessageA(rich, 0x0030u, (WPARAM)font, 0);
        SendMessageA(rich, EM_EXLIMITTEXT, 0, 0x400000);
        ShowWindow(rich, 0);
        logging = 0;
        line("input", take_last_input());
        SetFocus(GetDlgItem(hwnd, 1));
        line("front", (DWORD)SetForegroundWindow(hwnd));
        logging = 1;
        SetTimer(hwnd, 1, 200, NULL);
        put("init.end\r\n");
        return 1;
    }
    return 0;
}

void entry(void) {
    DWORD fonts = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("richja: start\r\n");
    GetSystemMetrics(0);
    InitCommonControls();
    line("riched32", (DWORD)(LoadLibraryA("riched32.dll") != NULL));
    line("font", (DWORD)(AddFontMemResourceEx(SAKEDLG_FONT, sizeof SAKEDLG_FONT, NULL, &fonts) != NULL));
    SetCursorPos(5, 5);
    logging = 1;
    line("result", (DWORD)DialogBoxParamA(GetModuleHandleA(NULL), "RICHDLG", NULL, dialog_proc, 0));
    put("richja: end\r\n");
    ExitProcess(42);
}
