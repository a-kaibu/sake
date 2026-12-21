/*
 * クリップボードの縦断シナリオ (user32 の OpenClipboard・EmptyClipboard・SetClipboardData・GetClipboardData など):
 *
 * - 開く・閉じる: 二度開く、開かずに閉じる・空にする・置く・取る、別のスレッドが開いている間、持ち主と開いた窓。
 * - 置いた形式と、文字の形式の間の自動の変換 (CF_TEXT・CF_OEMTEXT・CF_UNICODETEXT・CF_LOCALE)、数え方と並び。
 * - 登録した形式、形式の名前、優先順位、通し番号。
 * - 遅い描画 (NULL を置く): WM_RENDERFORMAT・WM_RENDERALLFORMATS・WM_DESTROYCLIPBOARD。
 * - 知らせ: SetClipboardViewer の WM_DRAWCLIPBOARD と AddClipboardFormatListener の WM_CLIPBOARDUPDATE。
 *
 * クリップボードは機械で一つなので、始めに空にしてから測る。番号・手の値は書かず、比べた結果だけを書く。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WCHAR;

IMPORT BOOL WINAPI InSendMessage(void);
IMPORT BOOL WINAPI OpenClipboard(HWND owner);
IMPORT BOOL WINAPI CloseClipboard(void);
IMPORT BOOL WINAPI EmptyClipboard(void);
IMPORT HANDLE WINAPI SetClipboardData(UINT format, HANDLE memory);
IMPORT HANDLE WINAPI GetClipboardData(UINT format);
IMPORT BOOL WINAPI IsClipboardFormatAvailable(UINT format);
IMPORT int WINAPI CountClipboardFormats(void);
IMPORT UINT WINAPI EnumClipboardFormats(UINT format);
IMPORT int WINAPI GetPriorityClipboardFormat(UINT *formats, int count);
IMPORT int WINAPI GetClipboardFormatNameA(UINT format, char *name, int size);
IMPORT UINT WINAPI RegisterClipboardFormatA(LPCSTR name);
IMPORT UINT WINAPI RegisterClipboardFormatW(const WCHAR *name);
IMPORT DWORD WINAPI GetClipboardSequenceNumber(void);
IMPORT HWND WINAPI GetClipboardOwner(void);
IMPORT HWND WINAPI GetOpenClipboardWindow(void);
IMPORT HWND WINAPI SetClipboardViewer(HWND hwnd);
IMPORT HWND WINAPI GetClipboardViewer(void);
IMPORT BOOL WINAPI ChangeClipboardChain(HWND hwnd, HWND next);
IMPORT BOOL WINAPI AddClipboardFormatListener(HWND hwnd);
IMPORT BOOL WINAPI RemoveClipboardFormatListener(HWND hwnd);

IMPORT HANDLE WINAPI GlobalAlloc(DWORD flags, DWORD bytes);
IMPORT LPVOID WINAPI GlobalLock(HANDLE memory);
IMPORT BOOL WINAPI GlobalUnlock(HANDLE memory);
IMPORT DWORD WINAPI GlobalSize(HANDLE memory);
IMPORT DWORD WINAPI GlobalFlags(HANDLE memory);

#define MARK 1234u
#define GMEM_FIXED 0u
#define GMEM_MOVEABLE 2u
#define CF_TEXT 1u
#define CF_SYLK 4u
#define CF_OEMTEXT 7u
#define CF_UNICODETEXT 13u
#define CF_LOCALE 16u
#define CF_PRIVATEFIRST 0x200u
#define WM_RENDERFORMAT 0x0305u
#define WM_RENDERALLFORMATS 0x0306u
#define WM_DESTROYCLIPBOARD 0x0307u
#define WM_DRAWCLIPBOARD 0x0308u
#define WM_CHANGECBCHAIN 0x030Du
#define WM_CLIPBOARDUPDATE 0x031Du

static HWND first;
static HWND second;
static HWND dead;
static UINT custom;
/* メッセージを書くか。 */
static BOOL loud;

static void value(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

/* 窓を名前で表す。 */
static DWORD window_name(HWND hwnd) {
    return hwnd == NULL ? 0u : hwnd == first ? 1u : hwnd == second ? 2u : hwnd == dead ? 3u : 9u;
}

static HANDLE memory(DWORD flags, const void *bytes, DWORD size) {
    HANDLE handle = GlobalAlloc(flags, size);
    unsigned char *to = GlobalLock(handle);
    for (DWORD i = 0; i < size; i++) {
        to[i] = ((const unsigned char *)bytes)[i];
    }
    GlobalUnlock(handle);
    SetLastError(MARK);
    return handle;
}

static HANDLE text(LPCSTR string) {
    return memory(GMEM_MOVEABLE, string, length(string) + 1);
}

/* 形式の番号 (登録した形式は 0xC000 と書く)。 */
static UINT format_name(UINT format) {
    return format == custom ? 0xC000u : format;
}

static LRESULT CALLBACK window_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (loud && ((msg >= 0x0305u && msg <= 0x030Du) || msg == WM_CLIPBOARDUPDATE)) {
        put("  message window=");
        put_hex(window_name(hwnd));
        put(" msg=");
        put_hex(msg);
        put(" wparam=");
        put_hex(msg == WM_RENDERFORMAT ? format_name(wparam) : msg == WM_DRAWCLIPBOARD || msg == WM_CHANGECBCHAIN ? window_name((HWND)wparam) : wparam);
        put(" lparam=");
        put_hex(msg == WM_CHANGECBCHAIN || msg == WM_DRAWCLIPBOARD ? window_name((HWND)lparam) : (DWORD)lparam);
        put(" sent=");
        put_hex(InSendMessage() ? 1u : 0u);
        put(" open=");
        put_hex(window_name(GetOpenClipboardWindow()));
        put(" owner=");
        put_hex(window_name(GetClipboardOwner()));
        put("\r\n");
    }
    if (msg == WM_RENDERFORMAT) {
        SetClipboardData(wparam, text("rendered"));
        return 0;
    }
    if (msg == WM_RENDERALLFORMATS) {
        BOOL opened = OpenClipboard(hwnd);
        line("  renderall.open", (DWORD)opened);
        if (opened) {
            line("  renderall.set", SetClipboardData(CF_TEXT, text("all")) != NULL ? 1u : 0u);
            CloseClipboard();
        }
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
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

static HWND window(void) {
    return CreateWindowExA(0, "clipboard", "w", WS_POPUP, 0, 0, 10, 10, NULL, NULL, GetModuleHandleA(NULL), NULL);
}

static void open_as(const char *name, HWND hwnd) {
    SetLastError(MARK);
    value(name, (DWORD)OpenClipboard(hwnd));
}

/* 並びと数。 */
static void formats(const char *name) {
    UINT format = 0;
    DWORD guard = 0;
    put(name);
    put(":");
    SetLastError(MARK);
    do {
        format = EnumClipboardFormats(format);
        put(" ");
        put_hex(format_name(format));
        guard++;
    } while (format != 0 && guard < 24);
    put("\r\n");
    value("  end", 0);
    value("  count", (DWORD)CountClipboardFormats());
}

/* 取った中身: バイト数と先頭の 32 バイト。 */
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
    line("  size", size);
    line("  flags", GlobalFlags(got));
    bytes = GlobalLock(got);
    put("  bytes");
    for (DWORD i = 0; i < size && i < 32; i++) {
        static const char digits[] = "0123456789abcdef";
        char pair[4] = {' ', digits[bytes[i] >> 4], digits[bytes[i] & 15], 0};
        put(pair);
    }
    put("\r\n");
    GlobalUnlock(got);
    SetLastError(MARK);
}

/* 開いていないとき。 */
static void closed(void) {
    HANDLE handle = text("closed");
    SetLastError(MARK);
    value("closed.close", (DWORD)CloseClipboard());
    value("closed.empty", (DWORD)EmptyClipboard());
    value("closed.set", SetClipboardData(CF_TEXT, handle) != NULL ? 1u : 0u);
    value("closed.get", GetClipboardData(CF_TEXT) != NULL ? 1u : 0u);
    value("closed.enum", EnumClipboardFormats(0));
    value("closed.available", (DWORD)IsClipboardFormatAvailable(CF_TEXT));
    value("closed.count", (DWORD)CountClipboardFormats());
    value("closed.open_window", window_name(GetOpenClipboardWindow()));
}

/* 開く・持ち主・置く。 */
static void owners(void) {
    DWORD before;
    HANDLE handle;
    HANDLE got;
    open_as("null.open", NULL);
    value("null.open_window", window_name(GetOpenClipboardWindow()));
    open_as("null.again", NULL);
    open_as("null.with_window", first);
    value("null.open_window_after", window_name(GetOpenClipboardWindow()));
    value("null.empty", (DWORD)EmptyClipboard());
    value("null.owner", window_name(GetClipboardOwner()));
    formats("null.formats");
    before = GetClipboardSequenceNumber();
    value("null.set", SetClipboardData(CF_TEXT, text("null owner")) != NULL ? 1u : 0u);
    value("null.sequence", GetClipboardSequenceNumber() - before);
    formats("null.after_set");
    value("null.close", (DWORD)CloseClipboard());
    value("null.close_again", (DWORD)CloseClipboard());
    value("null.closed_available", (DWORD)IsClipboardFormatAvailable(CF_TEXT));
    value("null.closed_unicode", (DWORD)IsClipboardFormatAvailable(CF_UNICODETEXT));
    value("null.closed_other", (DWORD)IsClipboardFormatAvailable(CF_SYLK));

    open_as("first.open", first);
    value("first.open_window", window_name(GetOpenClipboardWindow()));
    value("first.owner_before", window_name(GetClipboardOwner()));
    open_as("first.other_window", second);
    before = GetClipboardSequenceNumber();
    value("first.empty", (DWORD)EmptyClipboard());
    value("first.empty_sequence", GetClipboardSequenceNumber() - before);
    value("first.empty_again", (DWORD)EmptyClipboard());
    value("first.owner", window_name(GetClipboardOwner()));
    contents("first.get_empty", CF_TEXT);
    handle = text("Hello");
    SetLastError(MARK);
    got = SetClipboardData(CF_TEXT, handle);
    value("first.set_is_handle", got == handle ? 1u : 0u);
    got = GetClipboardData(CF_TEXT);
    value("first.get_is_handle", got == handle ? 1u : 0u);
    contents("first.text", CF_TEXT);
    formats("first.formats");
    contents("first.unicode", CF_UNICODETEXT);
    contents("first.oem", CF_OEMTEXT);
    contents("first.locale", CF_LOCALE);
    contents("first.missing", CF_SYLK);
    contents("first.zero", 0);
    formats("first.formats_after_get");
    before = GetClipboardSequenceNumber();
    handle = text("Again");
    value("first.replace", SetClipboardData(CF_TEXT, handle) != NULL ? 1u : 0u);
    value("first.replace_sequence", GetClipboardSequenceNumber() - before);
    contents("first.replaced", CF_TEXT);
    contents("first.replaced_unicode", CF_UNICODETEXT);
    before = GetClipboardSequenceNumber();
    value("first.close", (DWORD)CloseClipboard());
    value("first.close_sequence", GetClipboardSequenceNumber() - before);
    value("first.owner_closed", window_name(GetClipboardOwner()));
    value("first.open_window_closed", window_name(GetOpenClipboardWindow()));
    open_as("gone.open", dead);
}

/* 他の形の文字と、文字でない形式。 */
static void kinds(void) {
    static const WCHAR wide[] = {'W', 0x3042, 0x00E9, 'z', 0};
    static const unsigned char raw[] = {1, 2, 0, 3, 4};
    static const char unterminated[] = {'a', 'b', 'c'};
    UINT wanted[3];
    open_as("wide.open", first);
    EmptyClipboard();
    value("wide.set", SetClipboardData(CF_UNICODETEXT, memory(GMEM_MOVEABLE, wide, sizeof wide)) != NULL ? 1u : 0u);
    formats("wide.formats");
    contents("wide.unicode", CF_UNICODETEXT);
    contents("wide.locale", CF_LOCALE);
    value("wide.custom", SetClipboardData(custom, memory(GMEM_MOVEABLE, raw, sizeof raw)) != NULL ? 1u : 0u);
    value("wide.fixed", SetClipboardData(CF_SYLK, memory(GMEM_FIXED, raw, sizeof raw)) != NULL ? 1u : 0u);
    value("wide.private", SetClipboardData(CF_PRIVATEFIRST, memory(GMEM_MOVEABLE, raw, sizeof raw)) != NULL ? 1u : 0u);
    contents("wide.custom_get", custom);
    contents("wide.fixed_get", CF_SYLK);
    formats("wide.all");
    wanted[0] = 3;
    wanted[1] = CF_SYLK;
    wanted[2] = CF_TEXT;
    value("priority.second", (DWORD)GetPriorityClipboardFormat(wanted, 3));
    value("priority.none", (DWORD)GetPriorityClipboardFormat(wanted, 1));
    CloseClipboard();
    open_as("reopen.open", second);
    contents("reopen.custom", custom);
    contents("reopen.fixed", CF_SYLK);
    contents("reopen.unicode", CF_UNICODETEXT);
    value("reopen.set_not_owner", SetClipboardData(CF_TEXT, text("other")) != NULL ? 1u : 0u);
    value("reopen.owner", window_name(GetClipboardOwner()));
    contents("reopen.text", CF_TEXT);
    formats("reopen.formats");
    EmptyClipboard();
    value("raw.set", SetClipboardData(CF_TEXT, memory(GMEM_MOVEABLE, unterminated, sizeof unterminated)) != NULL ? 1u : 0u);
    contents("raw.text", CF_TEXT);
    contents("raw.unicode", CF_UNICODETEXT);
    CloseClipboard();
}

static void names(void) {
    static const WCHAR wide[] = {'s', 'a', 'k', 'e', '-', 'c', 'l', 'i', 'p', 0};
    char name[32];
    SetLastError(MARK);
    value("name.wide_same", RegisterClipboardFormatW(wide) == custom ? 1u : 0u);
    value("name.length", (DWORD)GetClipboardFormatNameA(custom, name, sizeof name));
    put(name);
    put("\r\n");
    value("name.short", (DWORD)GetClipboardFormatNameA(custom, name, 5));
    put(name);
    put("\r\n");
    value("name.standard", (DWORD)GetClipboardFormatNameA(CF_TEXT, name, sizeof name));
    value("name.unknown", (DWORD)GetClipboardFormatNameA(0xFFFEu, name, sizeof name));
}

/* 遅い描画。 */
static void delayed(void) {
    loud = TRUE;
    put("delayed.open_empty:\r\n");
    OpenClipboard(first);
    EmptyClipboard();
    SetLastError(MARK);
    value("delayed.set", SetClipboardData(CF_TEXT, NULL) != NULL ? 1u : 0u);
    value("delayed.set_custom", SetClipboardData(custom, NULL) != NULL ? 1u : 0u);
    value("delayed.available", (DWORD)IsClipboardFormatAvailable(CF_TEXT));
    formats("delayed.formats");
    contents("delayed.get_unicode", CF_UNICODETEXT);
    contents("delayed.get", CF_TEXT);
    contents("delayed.get_again", CF_TEXT);
    CloseClipboard();
    put("delayed.closed:\r\n");
    open_as("delayed.other_open", second);
    contents("delayed.other_custom", custom);
    put("delayed.other_empty:\r\n");
    EmptyClipboard();
    SetClipboardData(custom, NULL);
    CloseClipboard();
    /* 描いていない形式を残して持ち主を壊す。 */
    OpenClipboard(dead = window());
    EmptyClipboard();
    SetClipboardData(CF_TEXT, NULL);
    SetClipboardData(custom, NULL);
    CloseClipboard();
    put("delayed.destroy:\r\n");
    DestroyWindow(dead);
    value("delayed.destroyed_owner", window_name(GetClipboardOwner()));
    OpenClipboard(first);
    formats("delayed.after_destroy");
    contents("delayed.after_destroy.text", CF_TEXT);
    CloseClipboard();
    /* 開いたままの窓を壊す。 */
    OpenClipboard(dead = window());
    DestroyWindow(dead);
    value("destroyed_open.window", window_name(GetOpenClipboardWindow()));
    open_as("destroyed_open.other", first);
    CloseClipboard();
}

/* 知らせ。 */
static void watchers(void) {
    SetLastError(MARK);
    put("viewer.set:\r\n");
    value("viewer.previous", window_name(SetClipboardViewer(second)));
    value("viewer.current", window_name(GetClipboardViewer()));
    value("listener.add", (DWORD)AddClipboardFormatListener(first));
    value("listener.add_again", (DWORD)AddClipboardFormatListener(first));
    pump("watch.nothing");
    put("watch.change:\r\n");
    OpenClipboard(first);
    EmptyClipboard();
    SetClipboardData(CF_TEXT, text("watch"));
    SetClipboardData(custom, text("watch"));
    put("watch.close:\r\n");
    CloseClipboard();
    pump("watch.after");
    put("watch.unchanged:\r\n");
    OpenClipboard(first);
    CloseClipboard();
    pump("watch.unchanged_after");
    SetLastError(MARK);
    value("viewer.change", (DWORD)ChangeClipboardChain(second, NULL));
    value("viewer.after", window_name(GetClipboardViewer()));
    value("listener.remove", (DWORD)RemoveClipboardFormatListener(first));
    value("listener.remove_again", (DWORD)RemoveClipboardFormatListener(first));
    loud = FALSE;
}

/* 別のスレッドが開いている間。 */
static HANDLE opened_event;
static HANDLE release_event;
static BOOL thread_opened;

static DWORD WINAPI opener(LPVOID parameter) {
    (void)parameter;
    thread_opened = OpenClipboard(NULL);
    SetEvent(opened_event);
    WaitForSingleObject(release_event, INFINITE);
    /* 閉じずに終わる。 */
    return 0;
}

static void threads(void) {
    HANDLE thread;
    opened_event = CreateEventA(NULL, TRUE, FALSE, NULL);
    release_event = CreateEventA(NULL, TRUE, FALSE, NULL);
    thread = CreateThread(NULL, 0, opener, NULL, 0, NULL);
    WaitForSingleObject(opened_event, INFINITE);
    line("thread.opened", (DWORD)thread_opened);
    open_as("thread.open", first);
    value("thread.open_window", window_name(GetOpenClipboardWindow()));
    value("thread.empty", (DWORD)EmptyClipboard());
    value("thread.get", GetClipboardData(CF_TEXT) != NULL ? 1u : 0u);
    value("thread.close", (DWORD)CloseClipboard());
    value("thread.available", (DWORD)IsClipboardFormatAvailable(CF_TEXT));
    SetEvent(release_event);
    WaitForSingleObject(thread, INFINITE);
    open_as("thread.after_exit", first);
    value("thread.after_exit_close", (DWORD)CloseClipboard());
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
    wc.class_name = "clipboard";
    RegisterClassA(&wc);
    first = window();
    second = window();
    dead = window();
    DestroyWindow(dead);
    custom = RegisterClipboardFormatA("sake-clip");
    OpenClipboard(first);
    EmptyClipboard();
    CloseClipboard();
    closed();
    owners();
    kinds();
    names();
    delayed();
    watchers();
    threads();
    OpenClipboard(first);
    EmptyClipboard();
    CloseClipboard();
    ExitProcess(42);
}
