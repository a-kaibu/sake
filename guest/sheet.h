/*
 * comctl32 の PropertySheet を問う (guest/sheetone.c の中身): 呼び返しの知らせ、ページの手続きに届くメッセージ、シートの子のウィンドウと位置、答えと最後のエラー。
 * ハンドルは名前に直して書く。
 */
#define OUT_HELD 0x80000
#include "out.h"
#include "user.h"

IMPORT int WINAPI PropertySheetA(const void *header);
IMPORT void *WINAPI CreatePropertySheetPageA(const void *page);
#ifdef SHEET_WIDE
IMPORT int WINAPI PropertySheetW(const void *header);
IMPORT void *WINAPI CreatePropertySheetPageW(const void *page);
IMPORT BOOL WINAPI IsWindowUnicode(HWND hwnd);
#endif
typedef unsigned short WORD;
typedef BOOL(CALLBACK *EACH)(HWND, LPARAM);
IMPORT BOOL WINAPI EnumChildWindows(HWND parent, EACH each, LPARAM param);
IMPORT int WINAPI GetClassNameA(HWND hwnd, char *text, int size);
IMPORT int WINAPI GetWindowTextA(HWND hwnd, char *text, int size);
#ifdef SHEET_WIDE
IMPORT int WINAPI GetWindowTextW(HWND hwnd, unsigned short *text, int size);
#endif
IMPORT int WINAPI GetDlgCtrlID(HWND hwnd);
IMPORT HWND WINAPI GetDlgItem(HWND hwnd, int id);
IMPORT HWND WINAPI GetParent(HWND hwnd);
IMPORT HWND WINAPI GetFocus(void);
IMPORT BOOL WINAPI GetWindowRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI GetClientRect(HWND hwnd, RECT *rect);
IMPORT BOOL WINAPI IsWindowVisible(HWND hwnd);
IMPORT BOOL WINAPI IsWindowEnabled(HWND hwnd);

typedef struct { DWORD size, flags; HINSTANCE instance; const void *template_; DWORD icon; LPCSTR title; void *proc; DWORD param; void *callback; DWORD *refs; LPCSTR heading, subheading; } PAGE;
typedef struct { DWORD size, flags; HWND parent; HINSTANCE instance; DWORD icon; LPCSTR caption; UINT count; DWORD start; void *pages; void *callback; } HEADER;
typedef struct { HWND from; UINT id; int code; LPARAM param; } NOTIFY;

#define PSM(n) (0x400 + (n))
enum { SETCURSEL = PSM(101), CHANGED = PSM(104), QUERYSIBLINGS = PSM(108), SETWIZBUTTONS = PSM(112), PRESS = PSM(113), GETTAB = PSM(116), CURRENTPAGE = PSM(118), HWNDTOINDEX = PSM(129) };
enum { BACK, NEXT, FINISH, OK, APPLY, CANCEL };

/* 0 でなければ、ページはこの知らせに refused_with を答える */
static int refused_code;
static LONG refused_with;
static HWND sheet, pages[5];
/* 番号 skipper のページは PSN_SETACTIVE に skip_with を、番号 chooser のページは PSN_QUERYINITIALFOCUS に自分の chosen_id の部品 (0 ならシートの取り消しのボタン) を答える */
static int skipper = -1, chooser = -1, chosen_id;
/* PSP_USEREFPARENT のページが数える参照の数 */
static DWORD counted;
/* PSPCB_CREATE に 0 を返すページの番号 (無ければ -1、全てなら -2) */
static int refusing = -1;
static LONG skip_with;
#ifdef SHEET_VARIANTS
/* ヘッダーの変種: 持ち主、呼び返しの無い形、PSH_PROPSHEETPAGE の配列 */
static HWND owner;
static BOOL without_callback, as_array;
/* ページの旗。resources なら、ひな形は資源の 100 + ページの番号 */
static DWORD page_flags = 0x89;
/* 0 でなければ、二番目のページの旗 */
static DWORD second_flags;
static BOOL resources;
static DWORD resource_base = 100;
#endif
static void *handles[5];
static int count, step, answer, veto = -1;
static const int *script;
static BOOL quiet;

static void number(LONG value) {
    char text[12];
    int at = 11;
    DWORD rest = value < 0 ? 0u - (DWORD)value : (DWORD)value;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + rest % 10);
        rest /= 10;
    } while (rest != 0);
    if (value < 0) {
        text[--at] = '-';
    }
    put(text + at);
}

static void what(DWORD value) {
    int i;
    char name[24];
    if (value != 0 && (HWND)value == sheet) {
        put("sheet");
        return;
    }
    for (i = 0; i < count; i++) {
        if (value != 0 && (HWND)value == pages[i]) {
            put("page");
            number(i);
            return;
        }
    }
    if (value >= 0x10000 && value < 0xffff0000u && IsWindow((HWND)value)) {
        name[0] = 0;
        GetClassNameA((HWND)value, name, sizeof name);
        put(name);
        put("#");
        number(GetDlgCtrlID((HWND)value));
    } else if (value >= 0x10000 && value < 0xffff8000u) {
        put("*");
    } else {
        number((LONG)value);
    }
}

static void error(void) {
    DWORD now = GetLastError();
    put(" e=");
    number((LONG)now);
    put("\r\n");
    SetLastError(now);
}

static void rect_of(HWND hwnd) {
    RECT base, own, inner;
    GetWindowRect(sheet, &base);
    GetWindowRect(hwnd, &own);
    GetClientRect(hwnd, &inner);
    put(" at ");
    number(own.left - base.left);
    put(",");
    number(own.top - base.top);
    put(" ");
    number(own.right - own.left);
    put("x");
    number(own.bottom - own.top);
    put(" client ");
    number(inner.right);
    put("x");
    number(inner.bottom);
}

/* Unicode の窓の題名は W で読み、ASCII の題名をバイトにする。題名の無いタブ (12320) は A で読む。 */
static void title_of(HWND hwnd, char *text, int size) {
#ifdef SHEET_WIDE
    if (IsWindowUnicode(hwnd) && GetDlgCtrlID(hwnd) != 12320) {
        unsigned short wide[128];
        int i;
        wide[0] = 0;
        GetWindowTextW(hwnd, wide, 128);
        for (i = 0; i + 1 < size && wide[i] != 0; i++) {
            text[i] = (char)wide[i];
        }
        text[i] = 0;
        return;
    }
#endif
    GetWindowTextA(hwnd, text, size);
}

static BOOL CALLBACK each(HWND hwnd, LPARAM param) {
    char text[64];
    (void)param;
    put("    ");
    what((DWORD)hwnd);
    if (GetParent(hwnd) != sheet) {
        put(" in ");
        what((DWORD)GetParent(hwnd));
    }
    put(" ");
    put_hex((DWORD)GetWindowLongA(hwnd, -16));
    put(" ");
    put_hex((DWORD)GetWindowLongA(hwnd, -20));
    rect_of(hwnd);
    put(IsWindowVisible(hwnd) ? " seen" : " hidden");
    put(IsWindowEnabled(hwnd) ? "" : " disabled");
    put(" \"");
    text[0] = 0;
    title_of(hwnd, text, sizeof text);
    put(text);
    put("\"\r\n");
    return TRUE;
}

static void dump(void) {
    DWORD now = GetLastError();
    put("  focus ");
    what((DWORD)GetFocus());
    put("\r\n");
    each(sheet, 0);
    EnumChildWindows(sheet, each, 0);
#ifdef DUMP_REFERENCES
    put("  references ");
    number((LONG)counted);
    put("\r\n");
#endif
#ifdef DUMP_SELECTION
    put("  selected ");
    number((LONG)SendMessageA(GetDlgItem(sheet, 12320), 0x130b, 0, 0));
    put("\r\n");
#endif
    SetLastError(now);
}

static LRESULT ask(UINT message, WPARAM wparam, LPARAM lparam) {
    LRESULT result;
    put("  send ");
    number((LONG)message - 0x400);
    put("\r\n");
    result = SendMessageA(sheet, message, wparam, lparam);
    put("  answered ");
    what((DWORD)result);
    error();
    return result;
}

#if defined(STOP_AT_TICK) || defined(WATCH_CLOSE)
/* PSN_SETACTIVE から最初のタイマまでか、閉じる間に、シートとボタンに届くメッセージ */
IMPORT LRESULT WINAPI CallWindowProcA(void *proc, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
static BOOL watching;
#ifdef WATCH_ERASE
IMPORT int WINAPI GetClipBox(void *dc, RECT *rect);
#endif
static HWND watched[4];
static void *before[4];
#ifdef SHEET_WIDE
/* Unicode の窓は W の関数で差し替える。 */
IMPORT LRESULT WINAPI CallWindowProcW(void *proc, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam);
IMPORT LONG WINAPI SetWindowLongW(HWND hwnd, int index, LONG value);
static BOOL wide_window[4];
#endif

static LRESULT chain(int i, HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
#ifdef SHEET_WIDE
    if (wide_window[i]) {
        return CallWindowProcW(before[i], hwnd, message, wparam, lparam);
    }
#endif
    return CallWindowProcA(before[i], hwnd, message, wparam, lparam);
}

static LRESULT CALLBACK watch(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    int i = hwnd == watched[0] ? 0 : hwnd == watched[1] ? 1 : hwnd == watched[2] ? 2 : 3;
    DWORD now = GetLastError();
    /* 他のプロセスの送るものと、ポインタの位置で数の変わるもの */
    if (watching && message < 0xc000 && message != 0x7f && message != 0x3d && message != 0xc && message != 0xd && message != 0x84 && message != 0x20 && message != 0x200) {
        put("  to ");
        what((DWORD)hwnd);
        put(" ");
        put_hex(message);
        put(" ");
        what(wparam);
        put(" ");
        what((DWORD)lparam);
        error();
    }
#ifdef WATCH_ERASE
    /* シートの背景を消す時の DC の切り抜き (GetClipBox の答えと長方形) と、手続きの答え */
    if (watching && message == 0x14 && i == 0) {
        RECT clip = {0, 0, 0, 0};
        int kind = GetClipBox((void *)wparam, &clip);
        LRESULT result;
        put("  clip ");
        number(kind);
        put(" ");
        number(clip.left);
        put(",");
        number(clip.top);
        put(",");
        number(clip.right);
        put(",");
        number(clip.bottom);
        put("\r\n");
        SetLastError(now);
        result = chain(i, hwnd, message, wparam, lparam);
        now = GetLastError();
        put("  erased ");
        number(result);
        put("\r\n");
        SetLastError(now);
        return result;
    }
#endif
    SetLastError(now);
    return chain(i, hwnd, message, wparam, lparam);
}

static void watch_on(int i, HWND hwnd) {
    DWORD now = GetLastError();
    /* 適用の後とページの切り替えでも PSN_SETACTIVE は来る。同じ場所のウィンドウが生きている間は差し替えない。 */
    if (watched[i] != NULL && IsWindow(watched[i])) {
        SetLastError(now);
        return;
    }
    watched[i] = hwnd;
    #ifdef SHEET_WIDE
    wide_window[i] = IsWindowUnicode(hwnd);
    if (wide_window[i]) {
        before[i] = (void *)SetWindowLongW(hwnd, -4, (LONG)watch);
        SetLastError(now);
        return;
    }
#endif
    before[i] = (void *)SetWindowLongA(hwnd, -4, (LONG)watch);
    SetLastError(now);
}
#endif

#ifdef SHEET_VARIANTS
static void CALLBACK tick(HWND hwnd, UINT message, UINT_PTR id, DWORD time);
#endif
#ifdef SHEET_EXTRA
/* 300 以上の番号の操作 */
static void extra(int code);
/* 0x46c (PSM_QUERYSIBLINGS) を受けた番号 sibling のページは sibling_answer を答える */
static int sibling = -1;
static LONG sibling_answer;
#endif

static int CALLBACK page_proc(HWND hwnd, UINT message, WPARAM wparam, LPARAM lparam) {
    int i;
    /* 他のプロセスが送るもの (WM_GETICON・WM_GETOBJECT) と、時刻で数の変わる描画 */
    if (message >= 0xc000 || message == 0x7f || message == 0x3d || message == 0xc || message == 0xd) {
        return FALSE;
    }
    if (message == 0x110) {
        pages[((const PAGE *)lparam)->param] = hwnd;
    }
#ifdef SHEET_VARIANTS
    /* 呼び返しの無いシートは、始めのページの WM_INITDIALOG でタイマを置く。 */
    if (message == 0x110 && without_callback && sheet == NULL) {
        sheet = GetParent(hwnd);
        SetTimer(sheet, 77, 30, tick);
    }
#endif
    put("  ");
    what((DWORD)hwnd);
    put(" ");
    put_hex(message);
    put(" ");
    what(wparam);
    put(" ");
    if (message == 0x4e) {
        const NOTIFY *n = (const NOTIFY *)lparam;
        what((DWORD)n->from);
        put("/");
        number((LONG)n->id);
        put("/");
        number(n->code);
        if (n->code <= -200 && n->code > -300) {
            put("/");
            what((DWORD)n->param);
        }
    } else {
        what((DWORD)lparam);
    }
    error();
#ifdef WATCH_ERASE
    /* 隠れたページにも WM_NCPAINT が届くので、見えるかを書く */
    if (message == 0x85) {
        put("  visible ");
        number(IsWindowVisible(hwnd));
        put("\r\n");
    }
#endif
#ifdef STOP_AT_TICK
    if (message == 0x4e && ((const NOTIFY *)lparam)->code == -200) {
        watch_on(0, sheet);
        watch_on(1, GetDlgItem(sheet, 1));
        watch_on(2, GetDlgItem(hwnd, 300));
        watching = TRUE;
    }
#endif
#ifdef WATCH_CLOSE
    if (message == 0x4e && ((const NOTIFY *)lparam)->code == -200) {
        watch_on(0, sheet);
        watch_on(1, GetDlgItem(sheet, 1));
        watch_on(2, GetDlgItem(hwnd, 300));
#ifdef WATCH_APPLY
        watch_on(3, GetDlgItem(sheet, 12321));
#endif
    }
#endif
#ifdef STOP_AT_SETACTIVE
    if (message == 0x4e && ((const NOTIFY *)lparam)->code == -200) {
        dump();
        put("sheetpage: end\r\n");
        put_held();
        ExitProcess(42);
    }
#endif
    if (message == 0x110) {
        return TRUE;
    }
#ifdef SHEET_EXTRA
    if (message == 0x46c && sibling >= 0 && hwnd == pages[sibling]) {
        SetWindowLongA(hwnd, 0, sibling_answer);
        return TRUE;
    }
#endif
    if (message == 0x4e) {
        i = hwnd == pages[0] ? 0 : hwnd == pages[1] ? 1 : 2;
        SetWindowLongA(hwnd, 0, ((const NOTIFY *)lparam)->code == refused_code ? refused_with : i == veto && ((const NOTIFY *)lparam)->code == -201 ? 1 : i == answer && ((const NOTIFY *)lparam)->code == -200 ? -1 : 0);
        if (hwnd == pages[skipper < 0 ? 4 : skipper] && ((const NOTIFY *)lparam)->code == -200) {
            SetWindowLongA(hwnd, 0, skip_with);
        }
        if (hwnd == pages[chooser < 0 ? 4 : chooser] && ((const NOTIFY *)lparam)->code == -213) {
            SetWindowLongA(hwnd, 0, (LONG)(chosen_id != 0 ? GetDlgItem(hwnd, chosen_id) : GetDlgItem(sheet, 2)));
        }
        return TRUE;
    }
    return FALSE;
}

static UINT CALLBACK page_call(HWND hwnd, UINT message, const PAGE *page) {
    put("  call");
    number((LONG)page->param);
    put(" ");
    number((LONG)message);
    put(" ");
    what((DWORD)hwnd);
    error();
    return message == 2 && (refusing == -2 || (int)page->param == refusing) ? 0 : 1;
}

#ifdef WATCH_SELECTION
/* タブの今の見出し (TCM_GETCURSEL) */
static void selection(void) {
    DWORD now = GetLastError();
    put("  selected ");
    number((LONG)SendMessageA(GetDlgItem(sheet, 12320), 0x130b, 0, 0));
    put("\r\n");
    SetLastError(now);
}
#endif

static void CALLBACK tick(HWND hwnd, UINT message, UINT_PTR id, DWORD time) {
    int now = script[step++];
    (void)message;
    (void)time;
#ifdef WATCH_ERROR
    /* 呼び返しが戻ってから次の操作までに、最後のエラーが変わったか */
    put(" tick");
    error();
#endif
#if defined(STOP_AT_TICK) || defined(WATCH_CLOSE)
    watching = FALSE;
#endif
    put(" tick ");
    number(now);
    error();
    if (step == 1) {
#ifdef SHEET_VARIANTS
        if (owner != NULL) {
            put("owned by ");
            put((HWND)GetWindowLongA(sheet, -8) == owner ? "owner" : "other");
            put(IsWindowEnabled(owner) ? " owner enabled\r\n" : " owner disabled\r\n");
        }
#endif
        dump();
#ifdef WATCH_ERROR
        /* 呼び返しの中で呼んだ関数の後の値 */
        put("  dumped");
        error();
#endif
#ifdef WATCH_SELECTION
        selection();
#endif
#ifdef SHEET_WIDE
        put("unicode ");
        number(IsWindowUnicode(sheet));
        number(IsWindowUnicode(pages[0]));
        number(IsWindowUnicode(GetDlgItem(sheet, 12320)));
        /* ウィザードに OK のボタンは無い */
        number(GetDlgItem(sheet, 1) ? IsWindowUnicode(GetDlgItem(sheet, 1)) : 0);
        put("\r\n");
#endif
#ifdef STOP_AT_TICK
        put("tab code ");
        put_hex((DWORD)SendMessageA(GetDlgItem(sheet, 12320), 0x87, 0, 0));
        put("\r\n");
        put("sheetshow: end\r\n");
        put_held();
        ExitProcess(42);
#endif
    }
#ifdef SHEET_EXTRA
    if (now >= 300) {
        extra(now - 300);
    } else
#endif
    if (now >= 200) {
        /* 押しボタンが押されたのと同じ WM_COMMAND (BN_CLICKED) */
#ifdef WATCH_CLOSE
        watching = TRUE;
#endif
        put("  command ");
        number(now - 200);
        put("\r\n");
        {
            LRESULT result = SendMessageA(sheet, 0x111, (WPARAM)(now - 200), (LPARAM)GetDlgItem(sheet, now - 200));
            put("  answered ");
            what((DWORD)result);
            error();
        }
    } else if (now >= 100) {
#ifdef WATCH_CLOSE
        watching = TRUE;
#endif
        if (now == 193) {
            skipper = (int)ask(HWNDTOINDEX, (WPARAM)ask(CURRENTPAGE, 0, 0), 0);
        } else if (now == 199) {
            veto = (int)ask(HWNDTOINDEX, (WPARAM)ask(CURRENTPAGE, 0, 0), 0);
        } else if (now == 198) {
            veto = -1;
        } else if (now == 197) {
            ask(CHANGED, (WPARAM)ask(CURRENTPAGE, 0, 0), 0);
        } else if (now == 196) {
            ask(QUERYSIBLINGS, 5, 6);
        } else if (now == 195) {
            dump();
        } else if (now >= 180) {
            ask(SETWIZBUTTONS, 0, now - 180);
        } else {
            ask(SETCURSEL, (WPARAM)(now - 100), 0);
        }
    } else {
#ifdef WATCH_CLOSE
        watching = TRUE;
#endif
        ask(PRESS, (WPARAM)now, 0);
    }
    if (script[step] < 0) {
        KillTimer(hwnd, id);
    }
}

static const WORD *skip(const WORD *at) {
    if (*at == 0xffff) {
        put("#");
        number(at[1]);
        return at + 2;
    }
    put("\"");
    while (*at != 0) {
        char one[2] = {0, 0};
        if (*at < 0x7f) {
            one[0] = (char)*at;
            put(one);
        } else {
            put("\\");
            number(*at);
            put(";");
        }
        at++;
    }
    put("\"");
    return at + 1;
}

static void template_(const WORD *at) {
    const DWORD *words = (const DWORD *)at;
    BOOL extended = at[0] == 1 && at[1] == 0xffff;
    DWORD style = extended ? words[3] : words[0];
    int items, i, k;
    put("  template ");
    put(extended ? "ex " : "old ");
    put_hex(style);
    put(" ");
    put_hex(extended ? words[2] : words[1]);
    at += extended ? 8 : 4;
    items = *at++;
    for (k = 0; k < 4; k++) {
        put(" ");
        number((short)*at++);
    }
    put(" ");
    at = skip(at);
    put(" ");
    at = skip(at);
    put(" ");
    at = skip(at);
    if (style & 0x40) {
        put(" ");
        number(*at++);
        if (extended) {
            put("/");
            number(at[0]);
            put("/");
            number(at[1]);
            at += 2;
        }
        put(" ");
        at = skip(at);
    }
    put("\r\n");
    for (i = 0; i < items; i++) {
        DWORD s, x;
        at = (const WORD *)(((DWORD)at + 3) & ~3u);
        words = (const DWORD *)at;
        s = extended ? words[2] : words[0];
        x = words[1];
        at += extended ? 6 : 4;
        put("    ");
        put_hex(s);
        put(" ");
        put_hex(x);
        for (k = 0; k < 4; k++) {
            put(" ");
            number((short)*at++);
        }
        put(" ");
        number(*at++);
        if (extended) {
            at++;
        }
        put(" ");
        at = skip(at);
        put(" ");
        at = skip(at);
        put(" ");
        number(*at);
        at += 1 + *at / 2;
        put("\r\n");
    }
}

static int CALLBACK sheet_call(HWND hwnd, UINT message, LPARAM lparam) {
    DWORD now = GetLastError();
    put(" sheet call ");
    number((LONG)message);
    put(hwnd == NULL ? " none" : " window");
#ifdef HIDE_RESOURCE_ERROR
    /* 資源のひな形のシートの初期化の呼び返しでの最後のエラーは、機械の MUI の状態で 0 か 15106 になる */
    if (!(resources && message == 1))
#endif
    {
        put(" e=");
        number((LONG)now);
    }
    put("\r\n");
    if (message == 1) {
        sheet = hwnd;
        dump();
#ifdef WATCH_SELECTION
        selection();
#endif
#ifdef STOP_AT_INITIALIZED
        put("sheetinit: end\r\n");
        put_held();
        ExitProcess(42);
#endif
        SetTimer(hwnd, 77, 30, tick);
    } else if (message == 2) {
        template_((const WORD *)lparam);
    } else {
        put("  param ");
        what((DWORD)lparam);
        put("\r\n");
    }
    SetLastError(now);
    return 0;
}

/* 200 x 120 の子のダイアログ。MS Shell Dlg 8 で、押しボタンを一つ持つ */
/* comctl32 が形を書き換えるので、書ける所に置く (書けない所に置くと Windows も落ちる)。 */
_Alignas(4) static WORD body[] = {
    0x0044, 0x4800, 0, 0, 1, 0, 0, 200, 120, 0, 0, 'T', 'i', 't', 0, 8, 'M', 'S', ' ', 'S', 'h', 'e', 'l', 'l', ' ', 'D', 'l', 'g', 0, 0,
    0x0000, 0x5001, 0, 0, 10, 20, 50, 14, 300, 0xffff, 0x80, 'G', 'o', 0, 0, 0,
};

/* 二つ目のページのひな形 (無ければ一つ目と同じ) */
static const WORD *other;

#ifdef SHEET_WIDE
#define SHEET_CAPTION (LPCSTR)L"Sheet"
#else
#define SHEET_CAPTION "Sheet"
#endif

static void run(const char *name, DWORD flags, int pages_, DWORD start, const int *steps) {
#ifdef SHEET_WIDE
    static const LPCSTR titles[] = {(LPCSTR)L"zero", (LPCSTR)L"one", (LPCSTR)L"two", (LPCSTR)L"three", (LPCSTR)L"four"};
#else
    static const LPCSTR titles[] = {"zero", "one", "two", "three", "four"};
#endif
    static PAGE page[5];
    HEADER header;
    int i, result;
    put(name);
    put("\r\n");
    script = steps;
    step = 0;
    count = pages_;
    sheet = NULL;
#if defined(STOP_AT_TICK) || defined(WATCH_CLOSE)
    watching = FALSE;
#endif
    for (i = 0; i < 5; i++) {
        pages[i] = NULL;
        page[i] = (PAGE){sizeof(PAGE), 0x1 | 0x8 | 0x80, GetModuleHandleA(NULL), i == 1 && other != NULL ? other : body, 0, titles[i], (void *)page_proc, (DWORD)i, (void *)page_call, NULL, NULL, NULL};
#ifdef SHEET_VARIANTS
        page[i].flags = i == 1 && second_flags != 0 ? second_flags : page_flags;
        if (page[i].flags & 0x40) {
            page[i].refs = &counted;
        }
        if (resources) {
            page[i].template_ = (const void *)(DWORD)(resource_base + i);
        }
#endif
    }
    SetLastError(1234);
#ifdef SHEET_VARIANTS
    for (i = 0; !as_array && i < pages_; i++) {
#else
    for (i = 0; i < pages_; i++) {
#endif
        #ifdef SHEET_WIDE
        handles[i] = CreatePropertySheetPageW(&page[i]);
#else
        handles[i] = CreatePropertySheetPageA(&page[i]);
#endif
    }
#ifdef SHEET_VARIANTS
    header = (HEADER){sizeof(HEADER), flags | (without_callback ? 0 : 0x100) | (as_array ? 0x8 : 0), owner, GetModuleHandleA(NULL), 0, SHEET_CAPTION, (UINT)pages_, start,
                      as_array ? (void *)page : (void *)handles, without_callback ? NULL : (void *)sheet_call};
#else
    header = (HEADER){sizeof(HEADER), flags | 0x100, NULL, GetModuleHandleA(NULL), 0, SHEET_CAPTION, (UINT)pages_, start, handles, (void *)sheet_call};
#endif
#ifdef SHEET_WIDE
    result = PropertySheetW(&header);
#else
    result = PropertySheetA(&header);
#endif
    put(" returned ");
    number(result);
    error();
}
