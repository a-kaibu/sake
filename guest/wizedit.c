/*
 * 見える入力欄の縦断シナリオ。体験版 c02c の Inno Setup は、フォルダを選ぶページを見えるページの中に作り、EDIT を元にした一行の欄を置いてから
 * 見せ、ウィザードのシステムメニューの「閉じる」を使えるようにして、欄へ SetFocus する。VCL は WM_SETFOCUS の中で全てを選んで (EM_SETSEL) から
 * 元の手続きに渡し、背景は自分のブラシで塗る。挿入点は点滅するので、フォーカスのある間の画素は DestroyCaret の後に書く。
 * 資源は guest/wizedit.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizedit"
#define WIZARD_PARTS_ONLY
#define WATCHED 9
#include "wizpaint.h"
#include "lastkey.h"
#include "wizfield.h"

IMPORT HMENU WINAPI GetSystemMenu(HWND hwnd, BOOL revert);
IMPORT BOOL WINAPI EnableMenuItem(HMENU menu, UINT item, UINT flags);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT BOOL WINAPI DestroyCaret(void);

#define SC_CLOSE 0xF060u

static HWND field;

static void ask(const char *name, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    call_begin(name);
    result = SendMessageA(hwnd, msg, wparam, lparam);
    call_end(name, (DWORD)result);
}

/* 欄の文字・選び・上限・変更の印・余白・書式の長方形・文字の位置。 */
static void facts(const char *name, HWND hwnd) {
    static char text[80];
    RECT rect = {0, 0, 0, 0};
    int saved = logging;
    logging = 0;
    put(name);
    put_value(" length", (DWORD)SendMessageA(hwnd, WM_GETTEXTLENGTH, 0, 0));
    put_value(" copied", (DWORD)SendMessageA(hwnd, WM_GETTEXT, sizeof(text), (LPARAM)text));
    put(" text=");
    put(text);
    put_value(" sel", (DWORD)SendMessageA(hwnd, EM_GETSEL, 0, 0));
    put_value(" limit", (DWORD)SendMessageA(hwnd, EM_GETLIMITTEXT, 0, 0));
    put_value(" modified", (DWORD)SendMessageA(hwnd, EM_GETMODIFY, 0, 0));
    put_value(" margins", (DWORD)SendMessageA(hwnd, EM_GETMARGINS, 0, 0));
    SendMessageA(hwnd, EM_GETRECT, 0, (LPARAM)&rect);
    put_rect(" format", &rect);
    put_value(" first", (DWORD)SendMessageA(hwnd, EM_POSFROMCHAR, 0, 0));
    put_value(" fourth", (DWORD)SendMessageA(hwnd, EM_POSFROMCHAR, 3, 0));
    put("\r\n");
    logging = saved;
}

static void close_item(HMENU menu, const char *name) {
    put(name);
    SetLastError(MARK);
    put_value(" state", GetMenuState(menu, SC_CLOSE, 0));
    put_value(" error", GetLastError());
    put("\r\n");
}

static void system_menu(HWND form) {
    HMENU menu;
    SetLastError(MARK);
    menu = GetSystemMenu(form, 0);
    put_value("sysmenu", menu != NULL);
    put_value(" error", GetLastError());
    put_value(" same", menu == GetSystemMenu(form, 0));
    put("\r\n");
    close_item(menu, "before");
    SetLastError(MARK);
    put_value("enabled", (DWORD)EnableMenuItem(menu, SC_CLOSE, 0));
    put_value(" error", GetLastError());
    put("\r\n");
    close_item(menu, "after");
}

/* 作って、VCL と同じ順に整える。 */
static HWND make_field(const char *name, int slot, const char *text, int y, HWND page) {
    HWND made = window(name, slot, "SakeField", 0x200, WS_FIELD, text, 0, y, 387, 20, page);
    facts("made", made);
    ask("reflected", made, CN_PARENTNOTIFY, 1, 0);
    ask("setfont", made, WM_SETFONT, (WPARAM)small, 1);
    facts("fonted", made);
    ask("margins", made, EM_SETMARGINS, 3, 0);
    facts("margined", made);
    ask("limit", made, EM_LIMITTEXT, 0, 0);
    ask("modify", made, EM_SETMODIFY, 0, 0);
    facts("limited", made);
    call_begin("keep");
    call_end("keep", (DWORD)SetWindowPos(made, NULL, 0, 0, 0, 0, 0x13u));
    reveal(made);
    return made;
}

static void field_pictures(HWND form) {
    picture("field", form, 44, 141, 391, 24);
    picture("other", form, 44, 171, 391, 24);
}

void entry(void) {
    HWND form;
    HWND inner;
    HWND page;
    HWND other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    form = open_wizard(&inner);
    logging = 1;
    page = window("page", 3, "SakePage", 0, WS_PAGE, "", 46, 66, 487, 219, inner);
    field = make_field("field", 5, "C:\\Program Files\\SAKE Sample\\\x8c\xa9\x96{", 77, page);
    other = make_field("other", 6, "\x91\xcc\x8c\xb1\x94\xc5 (d:)", 107, page);
    reveal(page);
    system_menu(form);
    focus("focus.field", field, next);
    caret("caret.field");
    facts("focused", field);
    ask("app", field, 0xB029u, 0, 0);
    deliver();
    state("drained");
    caret("caret.drained");
    put_value("destroyed", (DWORD)DestroyCaret());
    put("\r\n");
    quiet_wait();
    field_pictures(form);
    ask("dlgcode", field, WM_GETDLGCODE, 0, 0);
    ask("app", field, 0xB01Eu, 0, 0);
    ask("keyup", field, WM_KEYUP, 13, (LPARAM)0xC01C0001u);
    ask("cues", form, WM_CHANGEUISTATE, 0x10002u, 0);
    focus("focus.next", next, field);
    facts("left", field);
    deliver();
    quiet_wait();
    field_pictures(form);
    call_begin("hide");
    call_end("hide", (DWORD)SetWindowPos(page, NULL, 0, 0, 0, 0, 0x97u));
    deliver();
    facts("hidden", field);
    facts("hidden.other", other);
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
