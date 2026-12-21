/*
 * クリップボードの細かい規則 (guest/clipboard.c の続き):
 *
 * - 閉じた後に見える、作られた文字の形式の中身 (CF_TEXT・CF_OEMTEXT・CF_UNICODETEXT・CF_LOCALE)。1252 と 437 に
 *   無い字、0 で終わらない中身、途中の 0、CF_LOCALE を置いたとき、二つの文字の形式を置いたとき、遅い描画のとき。
 * - 通し番号の進み方と、WM_CLIPBOARDUPDATE の wParam。
 * - 置いた手と取った手: 閉じた後、もう一度開いた後、空にした後。
 * - 持ち主を壊すとき: 描いた形式だけ、描いていない形式、開いたまま。
 * - 見る窓の鎖: 二つ目の窓、鎖の途中を外す、窓を壊す、無い窓。
 * - 小さい引数: 形式 0、名前の大きさ 0 と 1、空の優先順位。
 *
 * 番号・手の値は書かず、比べた結果だけを書く。
 */
#include "clip.h"

IMPORT HANDLE WINAPI GetKeyboardLayout(DWORD thread);

static HWND first;
static HWND second;
static HWND dead;
static UINT custom;
static DWORD sequence;
/* 壊すときの順を書くか。 */
static BOOL watched;

static DWORD window_name(HWND hwnd) {
    return hwnd == NULL ? 0u : hwnd == first ? 1u : hwnd == second ? 2u : hwnd == dead ? 3u : 9u;
}

static UINT format_name(UINT format) {
    return format == custom ? 0xC000u : format;
}

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if ((msg >= 0x0305u && msg <= 0x030Du) || msg == WM_CLIPBOARDUPDATE || (watched && (msg == WM_DESTROY || msg == WM_NCDESTROY))) {
        BOOL windows = msg == WM_DRAWCLIPBOARD || msg == WM_CHANGECBCHAIN;
        put("  message window=");
        put_hex(window_name(hwnd));
        put(" msg=");
        put_hex(msg);
        put(" wparam=");
        put_hex(windows ? window_name((HWND)wparam) : msg == WM_RENDERFORMAT ? format_name(wparam) : wparam);
        put(" lparam=");
        put_hex(windows ? window_name((HWND)lparam) : (DWORD)lparam);
        put("\r\n");
    }
    if (msg == WM_RENDERFORMAT) {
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
    OpenClipboard(first);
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
    OpenClipboard(second);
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
    static const WCHAR wide[] = {'W', 0x3042, 0x00E9, 0x20AC, 0x2500, 'z', 0};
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
    set(CF_UNICODETEXT, wide, sizeof wide);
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
    begin("nothing");
    seen();
    /* 別の窓が、作られた形式を置き換えて閉じる。 */
    begin("replaced");
    set(CF_TEXT, high, sizeof high);
    CloseClipboard();
    OpenClipboard(second);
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
    OpenClipboard(second);
    formats();
    contents("  unicode", CF_UNICODETEXT);
    steps("  get_unicode");
    contents("  oem", CF_OEMTEXT);
    contents("  text", CF_TEXT);
    contents("  locale", CF_LOCALE);
    formats();
    CloseClipboard();
    steps("  close_again");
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
    OpenClipboard(first);
    got = GetClipboardData(CF_TEXT);
    line("  reopened.is_placed", got == placed ? 1u : 0u);
    again = GetClipboardData(CF_TEXT);
    line("  reopened.same", got == again ? 1u : 0u);
    got = GetClipboardData(CF_UNICODETEXT);
    again = GetClipboardData(CF_UNICODETEXT);
    line("  reopened.unicode_same", got == again ? 1u : 0u);
    got = GetClipboardData(CF_TEXT);
    CloseClipboard();
    line("  got.flags_closed", GlobalFlags(got));
    line("  got.size_closed", GlobalSize(got));
    OpenClipboard(first);
    again = GetClipboardData(CF_TEXT);
    line("  third.same", got == again ? 1u : 0u);
    EmptyClipboard();
    line("  got.flags_emptied", GlobalFlags(again));
    placed = text("one");
    SetClipboardData(CF_TEXT, placed);
    SetClipboardData(CF_TEXT, text("two"));
    line("  replaced.flags", GlobalFlags(placed));
    placed = text("three");
    SetClipboardData(CF_TEXT, placed);
    EmptyClipboard();
    line("  emptied.flags", GlobalFlags(placed));
    CloseClipboard();
}

/* 持ち主を壊す。 */
static void dying(void) {
    watched = TRUE;
    dead = window();
    SetLastError(MARK);
    put("dying.plain:\r\n");
    OpenClipboard(dead);
    EmptyClipboard();
    SetClipboardData(CF_TEXT, text("kept"));
    CloseClipboard();
    sequence = GetClipboardSequenceNumber();
    DestroyWindow(dead);
    steps("  sequence");
    line("  owner", window_name(GetClipboardOwner()));
    OpenClipboard(first);
    formats();
    CloseClipboard();
    /* 描いていない形式を、手続きが描かない (WM_RENDERALLFORMATS で開かない)。 */
    dead = window();
    put("dying.delayed:\r\n");
    OpenClipboard(dead);
    EmptyClipboard();
    SetClipboardData(custom, text("kept"));
    SetClipboardData(CF_TEXT, NULL);
    CloseClipboard();
    sequence = GetClipboardSequenceNumber();
    DestroyWindow(dead);
    steps("  sequence");
    OpenClipboard(first);
    formats();
    CloseClipboard();
    /* 開いたままの持ち主。 */
    dead = window();
    put("dying.open:\r\n");
    OpenClipboard(dead);
    EmptyClipboard();
    SetClipboardData(CF_TEXT, text("kept"));
    SetClipboardData(custom, NULL);
    sequence = GetClipboardSequenceNumber();
    DestroyWindow(dead);
    steps("  sequence");
    line("  opened", (DWORD)OpenClipboard(first));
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
    OpenClipboard(second);
    sequence = GetClipboardSequenceNumber();
    set(custom, "c", 2);
    CloseClipboard();
    steps("  set_only");
    pump("listen.set_only_after");
    begin("listen.twice");
    set(custom, "c", 2);
    CloseClipboard();
    OpenClipboard(first);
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
    OpenClipboard(first);
    EmptyClipboard();
    CloseClipboard();
    ExitProcess(42);
}
