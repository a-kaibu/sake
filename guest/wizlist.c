/*
 * 見えるウィザードの、アプリが行を描く LISTBOX の縦断シナリオ。体験版 c02c の Inno Setup の「追加タスク」のページは、隠れたページの中に
 * LISTBOX を元にしたゲストのクラス (TNewCheckListBox、様式 0x44310161: 高さの違う行を親に描かせ、文字を持つ) を作り、行を二つ足し、
 * 見せてからフォーカスを移し、フォーカスを得る中で二つ目の行を選ぶ。親は WM_MEASUREITEM に高さを答え、WM_DRAWITEM で、見出しの行は
 * 文字だけ、他の行は視覚スタイルのチェックと文字を描く。
 *
 * その前に、フォルダを決めた体験版と同じに、EnumWindows (このプロセスのウィンドウだけを書く) と、プロセスで最初の
 * SHPathPrepareForWriteA を在る道筋で呼ぶ。体験版と同じ Common-Controls 6 の manifest (guest/wizlist.rc) を持つ。
 *
 * 実行のたびに変わるものは書かない: WM_MEASUREITEM の itemWidth (Windows が書かないスタックの値) と itemData の値 (0 でないことだけを書く)。
 * フォーカスと選択の知らせを見張る他のプログラムは一覧へ LB_GETCOUNT を送り、最後のエラーも変える。このシナリオが尋ねていない LB_GETCOUNT と、
 * LB_SETCURSEL の後の最後のエラーも書かない。
 */
#define SCENARIO "wizlist"
#define WIZARD_PARTS_ONLY
#define WATCHED 12
#include "wizpaint.h"
#include "lastkey.h"
#include "wizfield.h"

IMPORT HANDLE WINAPI OpenThemeData(HWND hwnd, const unsigned short *classes);
IMPORT LONG WINAPI CloseThemeData(HANDLE theme);
IMPORT LONG WINAPI DrawThemeBackground(HANDLE theme, HANDLE dc, int part, int state, const RECT *rect, const RECT *clip);
IMPORT LONG WINAPI SHPathPrepareForWriteA(HANDLE owner, void *site, LPCSTR path, DWORD flags);
IMPORT BOOL WINAPI EnumWindows(BOOL(CALLBACK *proc)(HWND, LPARAM), LPARAM lparam);
IMPORT DWORD WINAPI GetWindowThreadProcessId(HWND hwnd, DWORD *process);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT LONG WINAPI GetWindowLongA(HWND hwnd, int index);
IMPORT BOOL WINAPI InvalidateRect(HWND hwnd, const RECT *rect, BOOL erase);
IMPORT BOOL WINAPI DestroyWindow(HWND hwnd);
IMPORT int WINAPI DrawTextA(HANDLE dc, LPCSTR text, int length, RECT *rect, UINT format);
IMPORT BOOL WINAPI DrawFocusRect(HANDLE dc, const RECT *rect);
IMPORT DWORD WINAPI GetTextColor(HANDLE dc);
IMPORT DWORD WINAPI GetBkColor(HANDLE dc);
IMPORT int WINAPI GetBkMode(HANDLE dc);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HANDLE dc);

#define WM_DRAWITEM 0x002Bu
#define WM_MEASUREITEM 0x002Cu
#define WM_DELETEITEM 0x002Du
#define WM_COMPAREITEM 0x0039u
#define CTLCOLORLISTBOX 0x0134u
#define LB_ADDSTRING 0x0180u
#define LB_RESETCONTENT 0x0184u
#define LB_SETCURSEL 0x0186u
#define LB_GETCURSEL 0x0188u
#define LB_GETTEXT 0x0189u
#define LB_GETTEXTLEN 0x018Au
#define LB_GETCOUNT 0x018Bu
#define LB_GETTOPINDEX 0x018Eu
#define LB_SETTOPINDEX 0x0197u
#define LB_GETITEMRECT 0x0198u
#define LB_GETITEMDATA 0x0199u
#define LB_SETITEMDATA 0x019Au
#define LB_GETITEMHEIGHT 0x01A1u
#define WM_QUERYUISTATE 0x0129u
#define LIST_STYLE 0x44310161u
#define ODS_SELECTED 1u

/* このシナリオが LB_GETCOUNT を尋ねているか。 */
static int counting;
/* 行を描いた DrawTextA と DrawFocusRect の、最後の答えと最後のエラー。 */
static DWORD drawn[4];

static const char *const TEXTS[2] = {"\x83\x41\x83\x43\x83\x52\x83\x93\x82\xF0\x92\xC7\x89\xC1\x82\xB7\x82\xE9:",
                                     "\x83\x66\x83\x58\x83\x4E\x83\x67\x83\x62\x83\x76\x82\xC9\x8D\xEC\x82\xE9(&D)"};
static HANDLE theme;
/* 一覧の色の問いに答えるブラシ。NULL なら page_brush と窓の色。 */
static HANDLE tint;
static HWND list;
static int checked;

static void put_item(const DWORD *item, int drawing) {
    put_value(" type", item[0]);
    put_value(" id", item[1]);
    put_value(" item", item[2]);
    if (drawing) {
        HANDLE dc = (HANDLE)item[6];
        put_value(" action", item[3]);
        put_value(" state", item[4]);
        put_window(" window", (HWND)item[5]);
        put_rect(" rect", (const RECT *)&item[7]);
        put_value(" data", item[11]);
        put_dc(dc);
        put_value(" text", GetTextColor(dc));
        put_value(" back", GetBkColor(dc));
        put_value(" mode", (DWORD)GetBkMode(dc));
    } else {
        put_value(" height", item[4]);
        put_value(" data", item[5] != 0);
    }
    put("\r\n");
}

/* 行を描く。見出しは文字だけ、他はチェックと文字。フォーカスの点線は、選ばれた行に、欄がフォーカスを持ち隠していないときだけ。 */
static void draw_item(const DWORD *item) {
    HANDLE dc = (HANDLE)item[6];
    RECT rect = *(const RECT *)&item[7];
    HANDLE old = SelectObject(dc, small);
    DWORD hidden = (DWORD)SendMessageA(list, WM_QUERYUISTATE, 0, 0);
    if (item[2] == 1) {
        RECT box;
        rect.left += 21;
        box.left = rect.left - 17;
        box.top = rect.top + (rect.bottom - rect.top - 13) / 2;
        box.right = box.left + 13;
        box.bottom = box.top + 13;
        DrawThemeBackground(theme, dc, 3, checked ? 5 : 1, &box, &box);
    }
    FillRect(dc, &rect, page_brush);
    rect.left++;
    SetTextColor(dc, GetSysColor(8));
    SetBkColor(dc, GetSysColor(5));
    SetLastError(MARK);
    drawn[0] = (DWORD)DrawTextA(dc, TEXTS[item[2]], -1, &rect, 0x40110u | (item[2] == 0 ? 0x800u : 0) | (hidden & 2 ? 0x100000u : 0));
    drawn[1] = GetLastError();
    if (item[2] == 1 && (item[4] & ODS_SELECTED) && GetFocus() == list && !(hidden & 1)) {
        SetLastError(MARK);
        drawn[2] = (DWORD)DrawFocusRect(dc, &rect);
        drawn[3] = GetLastError();
    }
    SelectObject(dc, old);
}

static LRESULT CALLBACK tasks_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD error = GetLastError();
    if (msg == WM_MEASUREITEM || msg == WM_DRAWITEM || msg == WM_DELETEITEM || msg == WM_COMPAREITEM) {
        DWORD *item = (DWORD *)lparam;
        if (logging) {
            indent();
            put_window("item", hwnd);
            put_value(" msg", msg);
            put_value(" error", error);
            put_value(" wparam", wparam);
            if (msg == WM_MEASUREITEM || msg == WM_DRAWITEM) {
                put_item(item, msg == WM_DRAWITEM);
            } else {
                put_value(" item", item[2]);
                put_value(" data", item[4]);
                put("\r\n");
            }
        }
        if (msg == WM_MEASUREITEM) {
            item[4] = item[2] == 0 ? 17 : 19;
        } else if (msg == WM_DRAWITEM) {
            int saved = logging;
            logging = 0;
            draw_item(item);
            logging = saved;
        }
        SetLastError(error);
        return 1;
    }
    if (msg == CTLCOLORLISTBOX) {
        if (logging) {
            indent();
            put_window("color", hwnd);
            put_value(" msg", msg);
            put_value(" error", error);
            put_window(" window", (HWND)lparam);
            put_dc((HANDLE)wparam);
            put("\r\n");
        }
        SetTextColor((HANDLE)wparam, tint != NULL ? 0x00102030u : GetSysColor(8));
        SetBkColor((HANDLE)wparam, tint != NULL ? 0x00F0E0D0u : GetSysColor(5));
        SetLastError(error);
        return (LRESULT)(tint != NULL ? tint : page_brush);
    }
    SetLastError(error);
    return form_proc(hwnd, msg, wparam, lparam);
}

/* VCL の一覧: 背景は自分のブラシで塗り、フォーカスを得ると、選んだ行が見出しなら次の行を選んでから元の手続きに渡す。 */
static LRESULT CALLBACK list_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (msg == WM_SETFOCUS) {
        SetLastError(MARK);
        SendMessageA(hwnd, LB_GETCURSEL, 0, 0);
        SendMessageA(hwnd, LB_SETCURSEL, 1, 0);
        SetLastError(MARK);
    }
    if (msg == LB_GETCOUNT && !counting) {
        DWORD error = GetLastError();
        LRESULT count = pass(hwnd, msg, wparam, lparam);
        SetLastError(error);
        return count;
    }
    if ((msg >= LB_ADDSTRING && msg <= LB_SETITEMDATA) || msg == LB_GETITEMHEIGHT) {
        DWORD error = GetLastError();
        LRESULT result;
        if (!logging) {
            return pass(hwnd, msg, wparam, lparam);
        }
        indent();
        put_window("list", hwnd);
        put_value(" msg", msg);
        put_value(" wparam", wparam);
        put("\r\n");
        depth++;
        SetLastError(error);
        result = pass(hwnd, msg, wparam, lparam);
        error = GetLastError();
        depth--;
        indent();
        put_value("answer", (DWORD)result);
        if (msg != LB_SETCURSEL) {
            put_value(" error", error);
        }
        put("\r\n");
        SetLastError(error);
        return result;
    }
    return field_proc(hwnd, msg, wparam, lparam);
}

static void ask(const char *name, UINT msg, WPARAM wparam, LPARAM lparam) {
    counting = msg == LB_GETCOUNT;
    call_begin(name);
    call_end(name, (DWORD)SendMessageA(list, msg, wparam, lparam));
    counting = 0;
}

static void item_rect(int index) {
    RECT rect = {0x11, 0x22, 0x33, 0x44};
    ask("item.rect", LB_GETITEMRECT, (WPARAM)index, (LPARAM)&rect);
    put_rect("rect", &rect);
    put("\r\n");
}

static void look(const char *name) {
    RECT rect;
    put(name);
    put_value(" style", (DWORD)GetWindowLongA(list, GWL_STYLE));
    put_value(" ex_style", (DWORD)GetWindowLongA(list, GWL_EXSTYLE));
    GetClientRect(list, &rect);
    put_rect(" client", &rect);
    put("\r\n");
}

static void place(const char *name, HWND hwnd, int x, int y, int cx, int cy, UINT flags) {
    call_begin(name);
    call_end(name, (DWORD)SetWindowPos(hwnd, NULL, x, y, cx, cy, flags));
}

static BOOL CALLBACK each(HWND hwnd, LPARAM lparam) {
    DWORD process = 0;
    DWORD error = GetLastError();
    GetWindowThreadProcessId(hwnd, &process);
    if (process != GetCurrentProcessId()) {
        return TRUE;
    }
    put_window("each", hwnd);
    put_value(" main", hwnd == main_form);
    if (IsWindowVisible(hwnd) || hwnd == main_form) {
        put_window(" owner", GetWindow(hwnd, GW_OWNER));
    }
    put_value(" visible", (DWORD)IsWindowVisible(hwnd));
    put_value(" error", error);
    put("\r\n");
    return hwnd != (HWND)lparam;
}

static void enumerate(const char *name, HWND last) {
    call_begin(name);
    call_end(name, (DWORD)EnumWindows(each, (LPARAM)last));
}

static void choose(HWND form) {
    call_begin("path.first");
    call_end("path.first", (DWORD)SHPathPrepareForWriteA(NULL, NULL, "C:\\", 0));
    call_begin("path.again");
    call_end("path.again", (DWORD)SHPathPrepareForWriteA(NULL, NULL, "C:\\", 0));
    enumerate("enum.main", main_form);
    enumerate("enum.form", form);
    enumerate("enum.all", NULL);
}

/* 体験版が WM_MEASUREITEM の中で行の高さを決める呼び方 (DT_CALCRECT を足す)。 */
static void measure(void) {
    static const UINT FLAGS[] = {0x40510u, 0x40D10u, 0x140510u};
    static const int WIDTHS[] = {466, 100, 40};
    HANDLE dc = GetDC(list);
    HANDLE old = SelectObject(dc, small);
    int i;
    for (i = 0; i < 18; i++) {
        RECT rect = {3, 1, 3 + WIDTHS[i % 3], 1};
        DWORD result;
        DWORD error;
        SetLastError(MARK);
        result = (DWORD)DrawTextA(dc, TEXTS[i / 9], -1, &rect, FLAGS[i / 3 % 3]);
        error = GetLastError();
        put_value("calc text", (DWORD)(i / 9));
        put_value(" flags", FLAGS[i / 3 % 3]);
        put_value(" width", (DWORD)WIDTHS[i % 3]);
        put_value(" result", result);
        put_rect(" rect", &rect);
        put_value(" error", error);
        put("\r\n");
    }
    SelectObject(dc, old);
    ReleaseDC(list, dc);
}

static void fill(void) {
    char text[64];
    int i;
    ask("count", LB_GETCOUNT, 0, 0);
    ask("top", LB_GETTOPINDEX, 0, 0);
    ask("top.set", LB_SETTOPINDEX, 0, 0);
    ask("font", WM_SETFONT, (WPARAM)small, 1);
    place("list.size", list, 0, 34, 487, 177, 0x14);
    place("list.still", list, 0, 0, 0, 0, 0x13);
    ask("reset", LB_RESETCONTENT, 0, 0);
    ask("add.title", LB_ADDSTRING, 0, (LPARAM)TEXTS[0]);
    ask("add.check", LB_ADDSTRING, 0, (LPARAM)TEXTS[1]);
    ask("count.two", LB_GETCOUNT, 0, 0);
    ask("selected", LB_GETCURSEL, 0, 0);
    for (i = 0; i < 2; i++) {
        item_rect(i);
        ask("height", LB_GETITEMHEIGHT, (WPARAM)i, 0);
        ask("length", LB_GETTEXTLEN, (WPARAM)i, 0);
        ask("text", LB_GETTEXT, (WPARAM)i, (LPARAM)text);
        put("text=");
        put(text);
        put("\r\n");
        ask("data", LB_GETITEMDATA, (WPARAM)i, 0);
    }
    ask("length.none", LB_GETTEXTLEN, 2, 0);
    look("filled");
}

void entry(void) {
    static const unsigned short BUTTON[] = {'B', 'u', 't', 't', 'o', 'n', 0};
    HWND inner;
    HWND form;
    HWND tasks;
    WNDCLASSA wc;
    RECT rect;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    form = open_wizard(&inner);
    logging = 1;
    choose(form);
    GetClassInfoA(module, "SakePage", &wc);
    wc.proc = tasks_proc;
    wc.instance = module;
    wc.class_name = "SakeTasks";
    put_value("SakeTasks", RegisterClassA(&wc) != 0);
    put("\r\n");
    inherit("LISTBOX", "SakeList", list_proc, 5, 5);
    tasks = window("tasks", 3, "SakeTasks", 0, WS_PAGE, "", 47, 66, 487, 219, inner);
    list = window("list", 5, "SakeList", 0, LIST_STYLE, "", 0, 34, 487, 177, tasks);
    look("made");
    theme = OpenThemeData(list, BUTTON);
    put_value("theme", theme != NULL);
    put("\r\n");
    measure();
    fill();
    reveal(list);
    look("revealed");
    reveal(tasks);
    focus("focus.tasks", tasks, next);
    focus("focus.list", list, tasks);
    ask("selected.focus", LB_GETCURSEL, 0, 0);
    deliver();
    quiet_wait();
    picture("list", form, 47, 100, 487, 60);
    put_value("drawn text", drawn[0]);
    put_value(" error", drawn[1]);
    put_value(" focus", drawn[2]);
    put_value(" error", drawn[3]);
    put("\r\n");
    checked = 1;
    call_begin("check");
    SendMessageA(list, LB_GETITEMRECT, 1, (LPARAM)&rect);
    call_end("check", (DWORD)InvalidateRect(list, &rect, 0));
    deliver();
    quiet_wait();
    picture("checked", form, 47, 100, 487, 60);
    ask("code", WM_GETDLGCODE, 0, 0);
    GetWindowRect(list, &rect);
    ask("hit", 0x0084u, 0, (LPARAM)((rect.top + 40) << 16 | (rect.left + 40)));
    ask("key.up", WM_KEYUP, 0x0D, (LPARAM)0xC01C0001u);
    focus("focus.next", next, list);
    deliver();
    quiet_wait();
    picture("left", form, 47, 100, 487, 60);
    SetLastError(MARK);
    SendMessageA(list, LB_SETCURSEL, 1, 0);
    put("chosen again\r\n");
    deliver();
    quiet_wait();
    tint = CreateSolidBrush(0x00C0B0A0u);
    SetLastError(MARK);
    SendMessageA(list, LB_SETCURSEL, 1, 0);
    deliver();
    quiet_wait();
    picture("tint.chosen", form, 47, 100, 487, 60);
    SetLastError(MARK);
    InvalidateRect(list, NULL, 0);
    deliver();
    quiet_wait();
    picture("tint.painted", form, 47, 100, 487, 60);
    tint = NULL;
    focus("focus.back", list, next);
    deliver();
    focus("focus.page", inner, list);
    place("tasks.hide", tasks, 0, 0, 0, 0, 0x97);
    deliver();
    ask("reset.last", LB_RESETCONTENT, 0, 0);
    ask("add.last", LB_ADDSTRING, 0, (LPARAM)TEXTS[0]);
    call_begin("destroy");
    call_end("destroy", (DWORD)DestroyWindow(list));
    put(SCENARIO ": end\r\n");
    ExitProcess(CloseThemeData(theme) == 0 ? 42 : 1);
}
