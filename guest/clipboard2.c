/*
 * クリップボードの細かい規則 (guest/clipboard.c の続き):
 *
 * - 閉じた後に見える、作られた文字の形式の中身 (CF_TEXT・CF_OEMTEXT・CF_UNICODETEXT・CF_LOCALE)。1252 と 437 に
 *   無い字、0 で終わらない中身、途中の 0、CF_LOCALE を置いたとき、二つの文字の形式を置いたとき、遅い描画のとき。
 * - 通し番号の進み方と、WM_CLIPBOARDUPDATE の wParam。
 * - 置いた手と取った手: 閉じた後、もう一度開いた後、空にした後。
 * - 持ち主を壊すとき: 描いた形式だけ、描いていない形式、開いたまま。
 * - 見る窓の鎖と知らせ: 二つ目の窓、鎖の途中を外す、窓を壊す、無い窓。
 * - 小さい引数: 形式 0、名前の大きさ 0 と 1、空の優先順位。
 *
 * 番号・手の値は書かず、比べた結果だけを書く。
 */
#include "clip.h"

#define WM_UAHDESTROYWINDOW 0x0090u

IMPORT HANDLE WINAPI GetKeyboardLayout(DWORD thread);

static HWND first;
static HWND second;
static HWND dead;
static UINT custom;
static DWORD sequence;
/* 壊すときの順を書くか。 */
static BOOL watched;
/* WM_RENDERFORMAT で描くか。 */
static BOOL renders = TRUE;

static DWORD window_name(HWND hwnd) {
    return hwnd == NULL ? 0u : hwnd == first ? 1u : hwnd == second ? 2u : hwnd == dead ? 3u : 9u;
}

static UINT format_name(UINT format) {
    return format == custom ? 0xC000u : format;
}

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if ((msg >= 0x0305u && msg <= 0x030Du) || msg == WM_CLIPBOARDUPDATE || (watched && (msg == WM_DESTROY || msg == WM_NCDESTROY || msg == WM_UAHDESTROYWINDOW))) {
        BOOL windows = msg == WM_DRAWCLIPBOARD || msg == WM_CHANGECBCHAIN;
        put("  message window=");
        put_hex(window_name(hwnd));
        put(" msg=");
        put_hex(msg);
        put(" wparam=");
        put_hex(windows ? window_name((HWND)wparam) : msg == WM_RENDERFORMAT ? format_name(wparam) : wparam);
        put(" lparam=");
        put_hex(windows ? window_name((HWND)lparam) : (DWORD)lparam);
        if (msg == WM_DRAWCLIPBOARD) {
            MSG posted;
            put(" posted=");
            put_hex((DWORD)PeekMessageA(&posted, NULL, WM_CLIPBOARDUPDATE, WM_CLIPBOARDUPDATE, PM_NOREMOVE));
        }
        if (msg == WM_DESTROY || msg == WM_NCDESTROY || msg == WM_DRAWCLIPBOARD) {
            put(" opened=");
            put_hex(window_name(GetOpenClipboardWindow()));
            put(" count=");
            put_hex((DWORD)CountClipboardFormats());
        }
        put("\r\n");
    }
    if (msg == WM_RENDERFORMAT && renders) {
        SetClipboardData(wparam, text("d\xE9"));
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static HWND window(void) {
    return CreateWindowExA(0, "clipboard2", "w", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static void pump(const char *name) {
    MSG msg;
    put(name);
    put(":\r\n");
    while (PeekMessageA(&msg, NULL, 0, 0, PM_REMOVE)) {
        DispatchMessageA(&msg);
    }
    SetLastError(MARK);
}

static void begin(const char *name) {
    put(name);
    put(":\r\n");
    open_clipboard(first);
    EmptyClipboard();
    sequence = GetClipboardSequenceNumber();
    SetLastError(MARK);
}

/* 前に見たときからの通し番号の進み。 */
static void steps(const char *name) {
    DWORD now = GetClipboardSequenceNumber();
    line(name, now - sequence);
    sequence = now;
}

static void contents(const char *name, UINT format) {
    HANDLE got;
    const unsigned char *bytes;
    DWORD size;
    SetLastError(MARK);
    got = GetClipboardData(format);
    value(name, got != NULL ? 1u : 0u);
    if (got == NULL) {
        return;
    }
    size = GlobalSize(got);
    line("    size", size);
    line("    flags", GlobalFlags(got));
    bytes = GlobalLock(got);
    put("    bytes");
    for (DWORD i = 0; i < size && i < 32; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[4] = {' ', digits[bytes[i] >> 4], digits[bytes[i] & 15], 0};
        put(pair);
    }
    put("\r\n");
    GlobalUnlock(got);
    SetLastError(MARK);
}

static void formats(void) {
    UINT format = 0;
    DWORD guard = 0;
    put("  formats:");
    do {
        format = EnumClipboardFormats(format);
        put(" ");
        put_hex(format_name(format));
        guard++;
    } while (format != 0 && guard < 24);
    put("\r\n");
    SetLastError(MARK);
}

/* 閉じ、別の窓で開いて、文字の形式を全て見る。 */
static void seen(void) {
    CloseClipboard();
    steps("  close");
    open_clipboard(second);
    formats();
    contents("  text", CF_TEXT);
    contents("  oem", CF_OEMTEXT);
    contents("  unicode", CF_UNICODETEXT);
    contents("  locale", CF_LOCALE);
    formats();
    steps("  get");
    CloseClipboard();
    steps("  close_again");
}

static void set(UINT format, const void *bytes, DWORD size) {
    value("  set", SetClipboardData(format, memory(GMEM_MOVEABLE, bytes, size)) != NULL ? 1u : 0u);
}

static void synthesized(void) {
    static const char high[] = "a\xE9\x80\xFF\x82\xA0";
    /* 1252 と 437 の両方にある字だけ。 */
    static const WCHAR wide[] = {'W', 0x00C4, 0x00E9, 0x00FF, 0x00BD, 'z', 0};
    static const WCHAR inner_wide[] = {'a', 0, 0x00E9, 0};
    /* 932 にある字と、似た字に替わる字と、無い字。 */
    static const WCHAR east[] = {'W', 0x3042, 0x00E9, 0x20AC, 0x2500, 'z', 0};
    static const char oem[] = "o\x82\xC4";
    static const char inner[] = "a\0b";
    static const char open_text[] = {'a', 'b', 'c'};
    static const WCHAR open_wide[] = {'a', 'b', 'c'};
    static const unsigned char odd_wide[] = {'a', 0, 'b', 0, 'c'};
    static const unsigned char kana[] = {0x82, 0xA0, 0x83, 0x5C, 0};
    static const DWORD japanese = 0x0411u;
    begin("text");
    set(CF_TEXT, high, sizeof high);
    seen();
    begin("wide");
    set(CF_UNICODETEXT, wide, sizeof wide);
    seen();
    begin("oem");
    set(CF_OEMTEXT, oem, sizeof oem);
    seen();
    begin("inner");
    set(CF_TEXT, inner, sizeof inner);
    seen();
    begin("inner_wide");
    set(CF_UNICODETEXT, inner_wide, sizeof inner_wide);
    seen();
    begin("open_text");
    set(CF_TEXT, open_text, sizeof open_text);
    seen();
    begin("open_wide");
    set(CF_UNICODETEXT, open_wide, sizeof open_wide);
    seen();
    begin("odd_wide");
    set(CF_UNICODETEXT, odd_wide, sizeof odd_wide);
    seen();
    begin("one");
    set(CF_TEXT, "", 1);
    seen();
    begin("text_then_wide");
    set(CF_TEXT, high, sizeof high);
    set(CF_UNICODETEXT, wide, sizeof wide);
    seen();
    begin("wide_then_text");
    set(CF_UNICODETEXT, wide, sizeof wide);
    set(CF_TEXT, high, sizeof high);
    seen();
    begin("oem_then_text");
    set(CF_OEMTEXT, oem, sizeof oem);
    set(CF_TEXT, high, sizeof high);
    seen();
    begin("locale_then_text");
    set(CF_LOCALE, &japanese, sizeof japanese);
    set(CF_TEXT, kana, sizeof kana);
    seen();
    begin("text_then_locale");
    set(CF_TEXT, kana, sizeof kana);
    set(CF_LOCALE, &japanese, sizeof japanese);
    seen();
    begin("locale_then_wide");
    set(CF_LOCALE, &japanese, sizeof japanese);
    set(CF_UNICODETEXT, east, sizeof east);
    seen();
    begin("locale_only");
    set(CF_LOCALE, &japanese, sizeof japanese);
    seen();
    begin("custom_only");
    set(custom, high, sizeof high);
    seen();
    begin("custom_then_text");
    set(custom, high, sizeof high);
    set(CF_TEXT, high, sizeof high);
    seen();
    begin("same_twice");
    set(custom, high, sizeof high);
    set(custom, oem, sizeof oem);
    seen();
    begin("nothing");
    seen();
    /* 別の窓が、作られた形式を置き換えて閉じる。 */
    begin("replaced");
    set(CF_TEXT, high, sizeof high);
    CloseClipboard();
    open_clipboard(second);
    set(CF_UNICODETEXT, wide, sizeof wide);
    steps("  replace");
    formats();
    seen();
    /* 遅い描画の形式から作る。 */
    begin("delayed");
    SetClipboardData(CF_TEXT, NULL);
    steps("  set_null");
    CloseClipboard();
    steps("  close");
    open_clipboard(second);
    formats();
    contents("  unicode", CF_UNICODETEXT);
    steps("  get_unicode");
    contents("  oem", CF_OEMTEXT);
    contents("  text", CF_TEXT);
    contents("  locale", CF_LOCALE);
    formats();
    CloseClipboard();
    steps("  close_again");
    /* 描かない手続き。 */
    renders = FALSE;
    begin("unrendered");
    SetClipboardData(CF_TEXT, NULL);
    contents("  text", CF_TEXT);
    contents("  text_again", CF_TEXT);
    formats();
    CloseClipboard();
    open_clipboard(first);
    contents("  unicode", CF_UNICODETEXT);
    formats();
    CloseClipboard();
    renders = TRUE;
}

/* 置いた手と取った手。 */
static void handles(void) {
    HANDLE placed;
    HANDLE got;
    HANDLE again;
    begin("handles");
    placed = text("handle");
    SetClipboardData(CF_TEXT, placed);
    line("  placed.flags", GlobalFlags(placed));
    line("  placed.size", GlobalSize(placed));
    CloseClipboard();
    line("  closed.flags", GlobalFlags(placed));
    line("  closed.size", GlobalSize(placed));
    open_clipboard(first);
    got = GetClipboardData(CF_TEXT);
    line("  reopened.is_placed", got == placed ? 1u : 0u);
    again = GetClipboardData(CF_TEXT);
    line("  reopened.same", got == again ? 1u : 0u);
    got = GetClipboardData(CF_UNICODETEXT);
    again = GetClipboardData(CF_UNICODETEXT);
    line("  reopened.unicode_same", got == again ? 1u : 0u);
    line("  reopened.unicode_first_size", GlobalSize(got));
    got = GetClipboardData(CF_LOCALE);
    again = GetClipboardData(CF_LOCALE);
    line("  reopened.locale_same", got == again ? 1u : 0u);
    value("  reopened.enum", EnumClipboardFormats(0));
    got = GetClipboardData(CF_TEXT);
    CloseClipboard();
    line("  got.flags_closed", GlobalFlags(got));
    line("  got.size_closed", GlobalSize(got));
    open_clipboard(first);
    again = GetClipboardData(CF_TEXT);
    line("  third.same", got == again ? 1u : 0u);
    EmptyClipboard();
    SetClipboardData(CF_TEXT, text("one"));
    SetClipboardData(CF_TEXT, text("two"));
    placed = text("three");
    line("  replaced.is_new", SetClipboardData(CF_TEXT, placed) == placed ? 1u : 0u);
    CloseClipboard();
}

/* 持ち主を壊す。 */
static void dying(void) {
    watched = TRUE;
    dead = window();
    SetLastError(MARK);
    put("dying.plain:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    SetClipboardData(CF_TEXT, text("kept"));
    CloseClipboard();
    sequence = GetClipboardSequenceNumber();
    DestroyWindow(dead);
    steps("  sequence");
    line("  owner", window_name(GetClipboardOwner()));
    open_clipboard(first);
    formats();
    CloseClipboard();
    /* 描いていない形式を、手続きが描かない (WM_RENDERALLFORMATS で開かない)。 */
    dead = window();
    put("dying.delayed:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    SetClipboardData(custom, text("kept"));
    SetClipboardData(CF_TEXT, NULL);
    CloseClipboard();
    sequence = GetClipboardSequenceNumber();
    DestroyWindow(dead);
    steps("  sequence");
    open_clipboard(first);
    formats();
    CloseClipboard();
    /* 開いたままの持ち主。 */
    dead = window();
    put("dying.open:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    SetClipboardData(CF_TEXT, text("kept"));
    SetClipboardData(custom, NULL);
    sequence = GetClipboardSequenceNumber();
    DestroyWindow(dead);
    steps("  sequence");
    line("  opened", (DWORD)open_clipboard(first));
    formats();
    CloseClipboard();
    watched = FALSE;
}

/* 見る窓の鎖と知らせ。 */
static void chains(void) {
    HWND third;
    pump("chain.before");
    value("chain.first", window_name(SetClipboardViewer(first)));
    value("chain.second", window_name(SetClipboardViewer(second)));
    begin("chain.change");
    set(CF_TEXT, "c", 2);
    CloseClipboard();
    value("chain.remove_first", (DWORD)ChangeClipboardChain(first, NULL));
    value("chain.head", window_name(GetClipboardViewer()));
    value("chain.remove_missing", (DWORD)ChangeClipboardChain(first, NULL));
    value("chain.remove_second", (DWORD)ChangeClipboardChain(second, first));
    value("chain.head_after", window_name(GetClipboardViewer()));
    value("chain.remove_last", (DWORD)ChangeClipboardChain(first, NULL));
    value("chain.head_empty", window_name(GetClipboardViewer()));
    value("chain.remove_none", (DWORD)ChangeClipboardChain(first, NULL));
    value("chain.set_null", window_name(SetClipboardViewer(NULL)));
    value("chain.head_null", window_name(GetClipboardViewer()));
    third = dead;
    value("chain.set_dead", window_name(SetClipboardViewer(third)));
    value("chain.change_dead", (DWORD)ChangeClipboardChain(third, NULL));
    value("listen.dead", (DWORD)AddClipboardFormatListener(third));
    value("listen.remove_dead", (DWORD)RemoveClipboardFormatListener(third));
    value("listen.null", (DWORD)AddClipboardFormatListener(NULL));
    dead = window();
    SetLastError(MARK);
    value("chain.set_dying", window_name(SetClipboardViewer(dead)));
    DestroyWindow(dead);
    SetLastError(MARK);
    value("chain.head_destroyed", window_name(GetClipboardViewer()));

    value("listen.first", (DWORD)AddClipboardFormatListener(first));
    value("listen.second", (DWORD)AddClipboardFormatListener(second));
    dead = window();
    AddClipboardFormatListener(dead);
    DestroyWindow(dead);
    begin("listen.empty");
    CloseClipboard();
    steps("  close");
    pump("listen.empty_after");
    begin("listen.custom");
    set(custom, "c", 2);
    CloseClipboard();
    steps("  close");
    pump("listen.custom_after");
    begin("listen.text");
    set(CF_TEXT, "c", 2);
    CloseClipboard();
    steps("  close");
    pump("listen.text_after");
    open_clipboard(second);
    sequence = GetClipboardSequenceNumber();
    set(custom, "c", 2);
    CloseClipboard();
    steps("  set_only");
    pump("listen.set_only_after");
    begin("listen.same_twice");
    set(custom, "c", 2);
    set(custom, "d", 2);
    CloseClipboard();
    steps("  close");
    pump("listen.same_twice_after");
    /* 見る窓と知らせの両方があるとき。 */
    SetClipboardViewer(second);
    begin("listen.viewed");
    set(custom, "c", 2);
    CloseClipboard();
    pump("listen.viewed_after");
    /* 見られている間に、描いていない形式を残して持ち主を壊す。 */
    dead = window();
    watched = TRUE;
    put("listen.dying:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    set(CF_TEXT, "c", 2);
    SetClipboardData(custom, NULL);
    CloseClipboard();
    pump("listen.dying_before");
    DestroyWindow(dead);
    pump("listen.dying_after");
    /* 見られている間に、開いたままの窓を壊す。 */
    dead = window();
    put("listen.dying_open:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    set(custom, "c", 2);
    DestroyWindow(dead);
    pump("listen.dying_open_after");
    /* 文字の形式と描いていない形式を置いて開いたまま。 */
    dead = window();
    put("listen.dying_open_text:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    set(CF_TEXT, "c", 2);
    SetClipboardData(custom, NULL);
    DestroyWindow(dead);
    pump("listen.dying_open_text_after");
    /* 持ち主でない窓が置いて、開いたまま壊れる。 */
    begin("listen.dying_opener");
    CloseClipboard();
    pump("listen.dying_opener_before");
    dead = window();
    open_clipboard(dead);
    set(CF_TEXT, "c", 2);
    DestroyWindow(dead);
    pump("listen.dying_opener_after");
    /* 変えたまま持ち主でない窓が消えた後に、変えずに開いて閉じる。 */
    line("  count", (DWORD)CountClipboardFormats());
    sequence = GetClipboardSequenceNumber();
    open_clipboard(first);
    CloseClipboard();
    steps("  sequence");
    line("  count_closed", (DWORD)CountClipboardFormats());
    pump("listen.dying_opener_reopened");
    /* 見られている間に、描いた形式だけの持ち主を壊す。 */
    dead = window();
    put("listen.dying_plain:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    set(CF_TEXT, "c", 2);
    CloseClipboard();
    pump("listen.dying_plain_before");
    DestroyWindow(dead);
    pump("listen.dying_plain_after");
    /* 描いていない CF_TEXT の他に CF_UNICODETEXT が在る持ち主を壊す。 */
    dead = window();
    put("listen.dying_wide:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    SetClipboardData(CF_TEXT, NULL);
    set(CF_UNICODETEXT, "c\0\0", 4);
    CloseClipboard();
    pump("listen.dying_wide_before");
    sequence = GetClipboardSequenceNumber();
    DestroyWindow(dead);
    steps("  sequence");
    open_clipboard(first);
    formats();
    CloseClipboard();
    pump("listen.dying_wide_after");
    /* 知らせた後に変えずに閉じた (文字の形式の足りない) 持ち主を壊す。 */
    dead = window();
    put("listen.dying_viewed:\r\n");
    open_clipboard(dead);
    EmptyClipboard();
    set(CF_TEXT, "c", 2);
    SetClipboardViewer(second);
    CloseClipboard();
    DestroyWindow(dead);
    line("  count", (DWORD)CountClipboardFormats());
    pump("listen.dying_viewed_after");
    /* 開いて変えた後に、見る窓を替える。 */
    begin("listen.view_open");
    set(CF_TEXT, "c", 2);
    SetClipboardViewer(second);
    line("  count", (DWORD)CountClipboardFormats());
    CloseClipboard();
    line("  count_closed", (DWORD)CountClipboardFormats());
    pump("listen.view_open_after");
    SetClipboardViewer(NULL);
    pump("listen.view_null_after");
    watched = FALSE;
    ChangeClipboardChain(second, NULL);
    begin("listen.twice");
    set(custom, "c", 2);
    CloseClipboard();
    open_clipboard(first);
    EmptyClipboard();
    CloseClipboard();
    pump("listen.twice_after");
    RemoveClipboardFormatListener(first);
    RemoveClipboardFormatListener(second);
}

static void small(void) {
    char name[8] = "xxxxxxx";
    UINT wanted[2] = {CF_TEXT, 0};
    begin("small");
    value("  priority.empty", (DWORD)GetPriorityClipboardFormat(wanted, 1));
    value("  set.zero", SetClipboardData(0, text("zero")) != NULL ? 1u : 0u);
    set(CF_TEXT, "s", 2);
    value("  priority.count_zero", (DWORD)GetPriorityClipboardFormat(wanted, 0));
    value("  enum.missing", EnumClipboardFormats(CF_SYLK));
    value("  available.zero", (DWORD)IsClipboardFormatAvailable(0));
    CloseClipboard();
    value("  name.size_zero", (DWORD)GetClipboardFormatNameA(custom, name, 0));
    put(name);
    put("\r\n");
    SetLastError(MARK);
    value("  name.size_one", (DWORD)GetClipboardFormatNameA(custom, name, 1));
    put(name);
    put("\r\n");
    SetLastError(MARK);
    value("  name.zero", (DWORD)GetClipboardFormatNameA(0, name, sizeof name));
}

void entry(void) {
    WNDCLASSA wc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = window_proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "clipboard2";
    RegisterClassA(&wc);
    first = window();
    second = window();
    dead = window();
    DestroyWindow(dead);
    custom = RegisterClipboardFormatA("sake-clip2");
    line("layout", (DWORD)GetKeyboardLayout(0));
    synthesized();
    handles();
    dying();
    chains();
    small();
    open_clipboard(first);
    EmptyClipboard();
    CloseClipboard();
    ExitProcess(42);
}
