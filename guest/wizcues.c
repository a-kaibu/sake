/*
 * 見えるウィザードの、フォーカスの点線と下線を隠す状態 (UI の状態) の縦断シナリオ。体験版 c02c の「次へ」をキーボードで押すと、隠した状態の
 * フォームの中に「戻る」のボタンを作り、最後の入力がキーボードなので、ボタンの WM_CHANGEUISTATE (UIS_INITIALIZE) が、フォームの全ての子の
 * 状態を戻す。始めに見えるフォームを隠す状態にし、キーを送ってからボタンを作る。マウスを動かすと最後の入力はキーボードでなくなり、
 * 子への UIS_INITIALIZE がまた隠す。資源は guest/wizcues.rc (Common-Controls 6 の manifest)。
 */
#define SCENARIO "wizcues"
#define WIZARD_PARTS_ONLY
#define WATCHED 13
#include "wizpaint.h"
#include "lastkey.h"

IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);

static void initialize(const char *name) {
    call_begin(name);
    call_end(name, (DWORD)SendMessageA(next, 0x0127u, 3, 0));
    call_begin("query");
    call_end("query", (DWORD)SendMessageA(next, 0x0129u, 0, 0));
    deliver();
}

void entry(void) {
    HWND app;
    HWND main_form;
    HWND form;
    HWND page;
    HWND text;
    HWND back;
    HWND cancel;
    int saved;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put(SCENARIO ": start\r\n");
    module = GetModuleHandleA(NULL);
    last_key();
    small = pick_font(-12, 400);
    add("SakeForm", (HBRUSH)16);
    add("SakePage", (HBRUSH)6);
    derive("BUTTON", "SakeButton", 3, 4);
    derive("STATIC", "SakeLabel", 5, 5);
    inherited[12] = inherited[3];
    app = CreateWindowExA(0, "SakeForm", "app", 0x94CA0000u, 512, 384, 0, 0, NULL, NULL, module, NULL);
    watch(0, app, "app");
    page_brush = CreateSolidBrush(GetSysColor(5));
    face_brush = CreateSolidBrush(GetSysColor(15));
    quiet_wait();
    main_form = CreateWindowExA(0, "SakeForm", "main", 0x06CF0000u, 1, 95, 320, 240, app, NULL, module, NULL);
    form = CreateWindowExA(0, "SakeForm", "form", 0x06CA0000u, 214, 174, 596, 371, main_form, NULL, module, NULL);
    watch(1, form, "form");
    page = window("page", 2, "SakePage", 0, WS_PAGE, "", 0, 0, 580, 289, form);
    next = window("next", 4, "SakeButton", 0, 0x44010001u, "&Next >", 362, 302, 97, 21, form);
    SendMessageA(next, WM_SETFONT, (WPARAM)small, 1);
    reveal(next);
    cancel = window("cancel", 3, "SakeButton", 0, 0x44010000u, "&Cancel", 471, 302, 97, 21, form);
    SendMessageA(cancel, WM_SETFONT, (WPARAM)small, 1);
    reveal(cancel);
    text = window("text", 5, "SakeLabel", 0, 0x44000180u, "Welcome", 205, 64, 351, 30, page);
    SendMessageA(text, WM_SETFONT, (WPARAM)small, 1);
    reveal(text);
    reveal(page);
    ShowWindow(form, 1);
    deliver();
    quiet_wait();
    logging = 1;
    /* 見えるフォームを隠す状態にする。 */
    call_begin("hide");
    call_end("hide", (DWORD)SendMessageA(form, 0x0127u, 0x00030001u, 0));
    deliver();
    saved = logging;
    logging = 0;
    quiet_wait();
    picture("next.hidden", form, 362, 302, 97, 21);
    last_key();
    logging = saved;
    /* 最後の入力がキーボードのまま、隠した状態のフォームの中に作る。 */
    back = window("back", 12, "SakeButton", 0, 0x44010000u, "< &Back", 265, 302, 97, 21, form);
    call_begin("font");
    call_end("font", (DWORD)SendMessageA(back, WM_SETFONT, (WPARAM)small, 1));
    reveal(back);
    state("made");
    deliver();
    quiet_wait();
    picture("back", form, 265, 302, 97, 21);
    picture("next", form, 362, 302, 97, 21);
    /* マウスを動かすと、最後の入力がキーボードでなくなる。 */
    initialize("after.key");
    mouse_corner();
    initialize("after.move");
    /* 隠したまま描き直してから、キーボードで戻す (体験版と同じ、点線の無い絵から)。もう一度隠して戻すと、前の絵に点線がある。 */
    call_begin("invalidate");
    call_end("invalidate", (DWORD)InvalidateRect(next, NULL, 0) + (DWORD)InvalidateRect(cancel, NULL, 0));
    deliver();
    picture("next.clean", form, 362, 302, 97, 21);
    last_key();
    initialize("again");
    picture("next.again", form, 362, 302, 97, 21);
    picture("cancel.again", form, 471, 302, 97, 21);
    mouse_corner();
    initialize("hidden");
    last_key();
    initialize("third");
    picture("next.third", form, 362, 302, 97, 21);
    put(SCENARIO ": end\r\n");
    ExitProcess(42);
}
