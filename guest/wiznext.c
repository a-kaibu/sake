/*
 * 見えるウィザードのページを替える縦断シナリオ。体験版 c02c の Inno Setup は、「次へ」を押すと、隠れたページを SetWindowPos (SWP_NOSIZE |
 * SWP_NOMOVE) で上に置き、中に折り返さない STATIC (SS_LEFTNOWORDWRAP) を作り、内側から順に見せて、前のページを隠し、文字を替え、見えるフォームの中に
 * 「戻る」のボタンを作って見せる。離したキーの WM_KEYUP はボタンの元の手続きへ渡る。最後の入力はキーボード
 * なので、フォーカスの点線と下線は隠れない (隠すのは guest/wizcues.c)。資源は guest/wiznext.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wiznext"
#define WIZARD_PARTS_ONLY
#define WATCHED 13
#include "wizpaint.h"
#include "lastkey.h"

IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

static HWND plain(const char *name, int slot, HWND parent, int x, int y, int cx, int cy) {
    return window(name, slot, "SakeForm", 0, WS_PAGE, "", x, y, cx, cy, parent);
}

static void arrange(const char *name, HWND hwnd, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(hwnd, NULL, 0, 0, 0, 0, flags));
}

void entry(void) {
    HWND app;
    HWND main_form;
    HWND form;
    HWND welcome;
    HWND text;
    HWND inner;
    HWND book;
    HWND first;
    HWND second;
    HWND note;
    HWND back;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(SCENARIO ": start\r\n");
    module = GetModuleHandleA(NULL);
    last_key();
    small = pick_font(-12, 400);
    add("SakeForm", (HBRUSH)16);
    add("SakePage", (HBRUSH)6);
    derive("BUTTON", "SakeButton", 3, 4);
    derive("STATIC", "SakeLabel", 5, 5);
    inherited[11] = inherited[5];
    inherited[12] = inherited[3];
    app = CreateWindowExA(0, "SakeForm", "app", 0x94CA0000u, 512, 384, 0, 0, NULL, NULL, module, NULL);
    watch(0, app, "app");
    page_brush = CreateSolidBrush(GetSysColor(5));
    face_brush = CreateSolidBrush(GetSysColor(15));
    quiet_wait();
    main_form = CreateWindowExA(0, "SakeForm", "main", 0x06CF0000u, 1, 95, 320, 240, app, NULL, module, NULL);
    form = CreateWindowExA(0, "SakeForm", "form", 0x06CA0000u, 214, 174, 596, 371, main_form, NULL, module, NULL);
    watch(1, form, "form");
    inner = plain("inner", 6, form, 0, 0, 580, 289);
    book = plain("book", 7, inner, 0, 58, 580, 230);
    first = plain("first", 8, book, 0, 0, 580, 230);
    second = plain("second", 9, book, 0, 0, 580, 230);
    welcome = window("welcome", 2, "SakePage", 0, WS_PAGE, "", 0, 0, 580, 289, form);
    next = window("next", 4, "SakeButton", 0, 0x44010001u, "&Next >", 362, 302, 97, 21, form);
    SendMessageA(next, WM_SETFONT, (WPARAM)small, 1);
    reveal(next);
    text = window("text", 5, "SakeLabel", 0, 0x44000180u, "Welcome", 205, 64, 351, 30, welcome);
    SendMessageA(text, WM_SETFONT, (WPARAM)small, 1);
    reveal(text);
    reveal(welcome);
    SendMessageA(form, 0x0127u, 3, 0);
    ShowWindow(form, 1);
    deliver();
    quiet_wait();
    logging = 1;
    /* もう上にいる子と、下にいる子を上へ (SWP_NOACTIVATE の無い旗)。 */
    arrange("top.already", first, 3);
    arrange("top.moved", second, 3);
    arrange("top.inner", inner, 3);
    note = window("note", 11, "SakeLabel", 0, 0x4400018Cu, "Please read the following && important information & more", 20, 9, 200, 26, second);
    SendMessageA(note, WM_SETFONT, (WPARAM)small, 1);
    reveal(note);
    reveal(second);
    reveal(book);
    /* 見えるフォームの中で、中の見せてある隠れたページを見せ、前のページを隠す。 */
    reveal(inner);
    state("revealed");
    arrange("hide", welcome, 0x97u);
    state("hidden");
    call_begin("text");
    call_end("text", (DWORD)SendMessageA(note, WM_SETTEXT, 0, (LPARAM) "License & Agreement: this line is longer than the control is wide\r\nsecond"));
    call_begin("invalidate");
    call_end("invalidate", (DWORD)InvalidateRect(note, NULL, 0));
    back = window("back", 12, "SakeButton", 0, 0x44010000u, "< &Back", 265, 302, 97, 21, form);
    call_begin("font");
    call_end("font", (DWORD)SendMessageA(back, WM_SETFONT, (WPARAM)small, 1));
    reveal(back);
    state("made");
    deliver();
    state("drained");
    quiet_wait();
    picture("back", form, 265, 302, 97, 21);
    picture("next", form, 362, 302, 97, 21);
    picture("note", form, 10, 60, 240, 40);
    picture("page", form, 0, 280, 580, 12);
    call_begin("keyup");
    call_end("keyup", (DWORD)SendMessageA(next, 0x0101u, 13, (LPARAM)0xC01C0001u));
    deliver();
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
