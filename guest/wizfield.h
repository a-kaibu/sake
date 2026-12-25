/*
 * 見えるウィザードの入力欄のゲスト (guest/wizedit.c・guest/wizlong.c) の部品: EDIT を元にした欄の手続きと、フォーカスと、ウィザードの組み立て。
 * guest/wizpaint.h を WIZARD_PARTS_ONLY で読んだ後に読む。
 */
#ifndef WIZFIELD_H
#define WIZFIELD_H

IMPORT int WINAPI FillRect(HANDLE dc, const RECT *rect, HBRUSH brush);
IMPORT BOOL WINAPI GetCaretPos(POINT *point);

#define EM_GETSEL 0x00B0u
#define EM_SETSEL 0x00B1u
#define EM_GETMODIFY 0x00B8u
#define EM_SETMODIFY 0x00B9u
#define EM_LIMITTEXT 0x00C5u
#define EM_SETMARGINS 0x00D3u
#define EM_GETMARGINS 0x00D4u
#define EM_GETLIMITTEXT 0x00D5u
#define EM_POSFROMCHAR 0x00D6u
#define EM_GETRECT 0x00B2u
#define WM_GETDLGCODE 0x0087u
#define WM_KEYUP 0x0101u
#define WM_CHANGEUISTATE 0x0127u
#define WS_FIELD 0x440100C0u

/* VCL の一行の欄はフォーカスを得ると全てを選び、複数行の欄は選びを変えない。 */
static int select_on_focus = 1;

/* VCL の入力欄: 背景は自分のブラシで塗り、フォーカスを得ると全てを選んでから元の手続きに渡す。 */
static LRESULT CALLBACK field_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_ERASEBKGND) {
        DWORD error = GetLastError();
        RECT rect;
        enter(hwnd, msg, wparam, lparam);
        GetClientRect(hwnd, &rect);
        FillRect((HANDLE)wparam, &rect, page_brush);
        leave(hwnd, msg, lparam, 1);
        SetLastError(error);
        return 1;
    }
    if (msg == WM_SETFOCUS && select_on_focus) {
        SetLastError(MARK);
        SendMessageA(hwnd, EM_SETSEL, 0, -1);
        SetLastError(MARK);
    }
    return derived_proc(hwnd, msg, wparam, lparam);
}

static void inherit(const char *base, const char *derived, WNDPROC proc, int first, int last) {
    WNDCLASSA info;
    int i;
    GetClassInfoA(module, base, &info);
    for (i = first; i <= last; i++) {
        inherited[i] = info.proc;
    }
    info.style = 0xB;
    info.proc = proc;
    info.instance = module;
    info.class_name = derived;
    put_value(derived, RegisterClassA(&info) != 0);
    put("\r\n");
}

static void focus(const char *name, HWND hwnd, HWND expected) {
    HWND before;
    call_begin(name);
    before = SetFocus(hwnd);
    SetLastError(MARK);
    call_end(name, before == expected);
    state(name);
}

static inline void caret(const char *name) {
    POINT at = {0x55, 0x66};
    put(name);
    put_value(" got", (DWORD)GetCaretPos(&at));
    put_value(" x", (DWORD)at.x);
    put_value(" y", (DWORD)at.y);
    put("\r\n");
}

/* 絵の中の COLOR_HIGHLIGHT を H と書かせる (色は Windows の配色で違う)。 */
static void name_highlight(void) {
    DWORD color = GetSysColor(13);
    highlight = (color & 0xFFu) << 16 | (color & 0xFF00u) | (color >> 16 & 0xFFu);
}

/* ウィザードの隠れた持ち主。 */
static HWND main_form;

/* 体験版と同じ持ち主の付いたウィザードを、「次へ」にフォーカスを置いて見せる。`inner` は見える中のページ。 */
static HWND open_wizard(HWND *inner) {
    HWND app;
    HWND form;
    put(SCENARIO ": start\r\n");
    module = GetModuleHandleA(NULL);
    last_key();
    small = pick_font(-12, 400);
    add("SakeForm", (HBRUSH)16);
    add("SakePage", (HBRUSH)16);
    inherit("BUTTON", "SakeButton", derived_proc, 4, 4);
    inherit("EDIT", "SakeField", field_proc, 5, 6);
    app = CreateWindowExA(0, "SakeForm", "app", 0x94CA0000u, 512, 384, 0, 0, NULL, NULL, module, NULL);
    watch(0, app, "app");
    page_brush = CreateSolidBrush(GetSysColor(5));
    face_brush = CreateSolidBrush(GetSysColor(15));
    quiet_wait();
    main_form = CreateWindowExA(0, "SakeForm", "main", 0x06CF0000u, 1, 95, 320, 240, app, NULL, module, NULL);
    form = CreateWindowExA(0, "SakeForm", "form", 0x06CA0000u, 214, 174, 596, 371, main_form, NULL, module, NULL);
    watch(1, form, "form");
    *inner = window("inner", 2, "SakePage", 0, WS_PAGE, "", 0, 0, 580, 289, form);
    next = window("next", 4, "SakeButton", 0, 0x44010001u, "&Next >", 362, 302, 97, 21, form);
    SendMessageA(next, WM_SETFONT, (WPARAM)small, 1);
    reveal(next);
    reveal(*inner);
    SendMessageA(form, WM_CHANGEUISTATE, 3, 0);
    ShowWindow(form, 1);
    deliver();
    quiet_wait();
    name_highlight();
    return form;
}

#endif
