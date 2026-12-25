/*
 * システムのクラスを元にしたゲストのクラスの縦断シナリオ (guest/richview.c・guest/stdctl.c) の共通の部分: クラスの情報、元の手続きを
 * CallWindowProcA で呼ぶ手続き、名前をつけて作る CreateWindowExA。winlog.h の後に読む。
 */
#ifndef SAKE_GUEST_DERIVED_H
#define SAKE_GUEST_DERIVED_H

IMPORT HCURSOR WINAPI LoadCursorA(HINSTANCE instance, LPCSTR name);
IMPORT BOOL WINAPI GetClassInfoA(HINSTANCE instance, LPCSTR name, WNDCLASSA *info);
IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT LRESULT WINAPI CallWindowProcA(WNDPROC proc, HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT LRESULT WINAPI SendMessageA(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam);
IMPORT void *WINAPI GetStockObject(int object);

#define WS_FORM 0x06CA0000u
#define WS_PAGE 0x46000000u
/* ゲストが足す、引数に番地を持つメッセージ。 */
#ifndef EXTRA_PLAIN
#define EXTRA_PLAIN(msg) 0
#endif
#define WM_SETTEXT 0x000Cu
#define WM_SETFONT 0x0030u
#define WM_NOTIFY 0x004Eu
#define WM_COMMAND 0x0111u
#define WM_NOTIFYFORMAT 0x0055u
/* VCL が親に届いた WM_PARENTNOTIFY を子へ渡し直す番号 (CN_BASE + WM_PARENTNOTIFY)。 */
#define CN_PARENTNOTIFY 0xBE10u

static HINSTANCE module;
/* 名前をつけたウィンドウの、元の手続き (無ければ DefWindowProcA)。 */
static WNDPROC inherited[WATCHED];

/* lparam が番地か番号の変わるハンドルのメッセージ (EM_STREAMIN は 0x449)。 */
static inline int hides_arguments(UINT msg) {
    return EXTRA_PLAIN(msg) || msg == WM_SETTEXT || msg == WM_GETTEXT || msg == WM_SETFONT || msg == 0x0449u || msg == WM_COMMAND || msg == WM_NOTIFY ||
           msg == WM_NOTIFYFORMAT;
}

static inline LRESULT pass(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    int i;
    for (i = 0; i < WATCHED; i++) {
        if (watched[i] == hwnd && inherited[i] != NULL) {
            return CallWindowProcA(inherited[i], hwnd, msg, wparam, lparam);
        }
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

/* 全て書いて元の手続きに任せる手続き。 */
static inline LRESULT CALLBACK derived_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    DWORD error = GetLastError();
    name_first(hwnd);
    SetLastError(error);
    if (unlogged(msg, lparam)) {
        return pass(hwnd, msg, wparam, lparam);
    }
    if (hides_arguments(msg)) {
        indent();
        put_window("proc", hwnd);
        put_value(" msg", msg);
        put_value(" error", error);
        if (msg == WM_COMMAND) {
            put_value(" wparam", wparam);
            put_window(" window", (HWND)lparam);
        }
#ifdef LOG_TEXT_SIZE
        if (msg == WM_GETTEXT) {
            put_value(" size", wparam);
        }
#endif
        if (msg == WM_NOTIFY) {
            put_value(" code", ((const DWORD *)lparam)[2]);
        }
        if (msg == WM_NOTIFYFORMAT) {
            put_window(" window", (HWND)wparam);
            put_value(" lparam", (DWORD)lparam);
        }
        put("\r\n");
        depth++;
        SetLastError(error);
    } else {
        enter(hwnd, msg, wparam, lparam);
    }
    result = pass(hwnd, msg, wparam, lparam);
    leave(hwnd, msg, lparam, result);
    return result;
}

static inline void class_info(const char *name, HINSTANCE instance, LPCSTR class_name, WNDCLASSA *info) {
    int i;
    BOOL found;
    DWORD error;
    for (i = 0; i < (int)sizeof(*info); i++) {
        ((unsigned char *)info)[i] = 0xAA;
    }
    SetLastError(MARK);
    found = GetClassInfoA(instance, class_name, info);
    error = GetLastError();
    put(name);
    put_value(" found", found != 0);
    put_value(" error", error);
    if (found) {
        put_value(" style", info->style);
        put_value(" proc", info->proc != NULL);
        put_value(" class_extra", (DWORD)info->class_extra);
        put_value(" window_extra", (DWORD)info->window_extra);
        put_value(" instance", info->instance == NULL ? 0 : info->instance == module ? 1 : 2);
        put_value(" icon", info->icon != NULL);
        put_value(" cursor", info->cursor == LoadCursorA(NULL, (LPCSTR)32512) ? 1 : info->cursor == LoadCursorA(NULL, (LPCSTR)32513) ? 2 : info->cursor == NULL ? 0 : 3);
        put_value(" background", (DWORD)info->background);
        put_value(" menu", (DWORD)info->menu_name);
        put_value(" same_name", info->class_name == class_name);
    } else {
        put_value(" kept", info->style == 0xAAAAAAAAu);
    }
    put("\r\n");
}

static inline HWND window(const char *name, int slot, const char *class_name, DWORD ex_style, DWORD style, const char *title, int x, int y, int cx, int cy, HWND parent) {
    HWND made;
    call_begin(name);
    name_next(slot, name);
    made = CreateWindowExA(ex_style, class_name, title, style, x, y, cx, cy, parent, NULL, module, NULL);
    call_end(name, made != NULL);
    return made;
}

#endif
