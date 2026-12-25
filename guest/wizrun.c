/*
 * 見えるウィザードの「インストール中」のページの縦断シナリオ。体験版 c02c の Inno Setup は、「次へ」と「戻る」を隠し、「キャンセル」へフォーカスを移し
 * (VCL は、隠れた「次へ」から既定の枠を外す)、見えないページに COMBOBOX を元にした一覧の欄を作って選びを尋ね、何も無い文字の STATIC を二つ見せて、
 * 後から文字を入れ、また何も無い文字に戻す。資源は guest/wizrun.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizrun"
#define WIZARD_PARTS_ONLY
#define WATCHED 13
#include "wizpaint.h"
#include "lastkey.h"
#include "wizfield.h"

IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);

#define BM_SETSTYLE 0x00F4u
#define CB_GETCOUNT 0x0146u
#define CB_GETCURSEL 0x0147u
#define CB_LIMITTEXT 0x0141u
#define CB_SETCURSEL 0x014Eu
#define CB_GETDROPPEDSTATE 0x0157u
/* WS_CHILD | WS_CLIPSIBLINGS | WS_VSCROLL | WS_TABSTOP | CBS_HASSTRINGS | CBS_AUTOHSCROLL | CBS_DROPDOWNLIST */
#define WS_CHOICE 0x44210243u

/* 既定の枠を持つボタン。 */
static HWND standard;

/* VCL のボタン: フォーカスを得ると、既定の枠を付けてから、前のボタンの枠を外し、元の手続きに渡す。 */
static LRESULT CALLBACK button_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_SETFOCUS && standard != hwnd) {
        HWND before = standard;
        standard = hwnd;
        SetLastError(MARK);
        SendMessageA(hwnd, BM_SETSTYLE, 1, 1);
        SetLastError(MARK);
        SendMessageA(before, BM_SETSTYLE, 0, 1);
    }
    return derived_proc(hwnd, msg, wparam, lparam);
}

/* COMBOBOX の元の手続き。 */
static WNDPROC combo_proc;

/* 元の COMBOBOX の手続き。WM_CREATE の答えは走らせるたびに違う番地なので、0 でなければ 1 にする。 */
static LRESULT CALLBACK steady_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result = CallWindowProcA(combo_proc, hwnd, msg, wparam, lparam);
    return msg == WM_CREATE ? result != 0 : result;
}

static void ask(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    call_begin(name);
    result = SendMessageA(hwnd, msg, wparam, lparam);
    call_end(name, (DWORD)result);
}

static void arrange(const char *name, HWND hwnd, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(hwnd, NULL, 0, 0, 0, 0, flags));
}

static void facts(const char *name, HWND hwnd) {
    RECT rect;
    put(name);
    GetWindowRect(hwnd, &rect);
    put_rect(" window", &rect);
    GetClientRect(hwnd, &rect);
    put_rect(" client", &rect);
    put_value(" style", (DWORD)GetWindowLongA(hwnd, -16));
    put_value(" ex_style", (DWORD)GetWindowLongA(hwnd, -20));
    put_window(" child", GetWindow(hwnd, 5));
    put("\r\n");
}

/* 文字を替えて、その場の描き方と、残った WM_PAINT を書く。 */
static void retitle(const char *name, HWND label, const char *text, HWND form) {
    ask(name, label, WM_SETTEXT, 0, (LPARAM)text);
    deliver();
    picture(name, form, 44, 64, 300, 34);
}

void entry(void) {
    HWND form;
    HWND inner;
    HWND page;
    HWND hidden;
    HWND cancel;
    HWND file;
    HWND status;
    HWND choice;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    module = GetModuleHandleA(NULL);
    inherit("STATIC", "SakeLabel", derived_proc, 7, 8);
    inherit("COMBOBOX", "SakeChoice", derived_proc, 9, 9);
    combo_proc = inherited[9];
    inherited[9] = steady_proc;
    inherit("BUTTON", "SakePush", button_proc, 10, 10);
    form = open_wizard(&inner);
    /* COLOR_HIGHLIGHT とボタンの色の近さは Windows の配色で違うので、絵では名前を使わない。 */
    highlight = 0xFF000000u;
    standard = next;
    cancel = window("cancel", 10, "SakePush", 0, 0x44010000u, "Cancel", 471, 302, 97, 21, form);
    SendMessageA(cancel, WM_SETFONT, (WPARAM)small, 1);
    reveal(cancel);
    deliver();
    quiet_wait();
    logging = 1;
    hidden = window("hidden", 11, "SakePage", 0, WS_PAGE, "", 46, 66, 487, 219, inner);
    page = window("page", 3, "SakePage", 0, WS_PAGE, "", 46, 66, 487, 219, inner);
    status = window("status", 7, "SakeLabel", 0, 0x4400018Cu, "", 0, 0, 487, 15, page);
    ask("status.font", status, WM_SETFONT, (WPARAM)small, 1);
    reveal(status);
    file = window("file", 8, "SakeLabel", 0, 0x4400018Cu, "", 0, 15, 487, 15, page);
    ask("file.font", file, WM_SETFONT, (WPARAM)small, 1);
    reveal(file);
    /* 体験版の順: フォーカスを「次へ」からフォームへ移してから「次へ」を隠し、「キャンセル」へ移す。 */
    focus("form.focus", form, next);
    arrange("next.hide", next, 0x97u);
    state("hidden");
    facts("next", next);
    ask("next.rename", next, WM_SETTEXT, 0, (LPARAM)"&Install");
    focus("cancel.focus", cancel, form);
    facts("next", next);
    facts("cancel", cancel);
    choice = window("choice", 9, "SakeChoice", 0x200, WS_CHOICE, "", 0, 34, 487, 21, hidden);
    facts("choice.made", choice);
    ask("choice.text", choice, WM_SETTEXT, 0, 0);
    ask("choice.font", choice, WM_SETFONT, (WPARAM)small, 1);
    facts("choice.fonted", choice);
    ask("choice.limit", choice, CB_LIMITTEXT, 255, 0);
    call_begin("choice.place");
    call_end("choice.place", (DWORD)SetWindowPos(choice, NULL, 0, 0, 0, 0, 0x13u));
    facts("choice.placed", choice);
    ask("choice.selected", choice, CB_GETCURSEL, 0, 0);
    ask("choice.count", choice, CB_GETCOUNT, 0, 0);
    ask("choice.dropped", choice, CB_GETDROPPEDSTATE, 0, 0);
    ask("choice.select_none", choice, CB_SETCURSEL, (WPARAM)-1, 0);
    reveal(page);
    state("shown");
    deliver();
    quiet_wait();
    picture("empty", form, 44, 64, 300, 34);
    picture("cancel", form, 471, 302, 97, 21);
    picture("next", form, 362, 302, 97, 21);
    retitle("status.text", status, "\x83t\x83H\x83\x8b\x83_\x82\xf0\x8d\xec\x90\xac\x82\xb5\x82\xc4\x82\xa2\x82\xdc\x82\xb7...", form);
    retitle("file.text", file, "C:\\Program Files (x86)\\SAKE \x8c\xa9\x96{\\unins000.exe", form);
    retitle("file.empty", file, "", form);
    retitle("file.empty_again", file, "", form);
    retitle("file.again", file, "C:\\SAKE\\sound.pak", form);
    call_begin("choice.destroy");
    call_end("choice.destroy", (DWORD)DestroyWindow(choice));
    deliver();
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
