/*
 * IME の開閉・変換の状態・変換中の文字のフォント (imm32 の ImmSetOpenStatus・ImmGetOpenStatus・ImmSetConversionStatus・
 * ImmGetConversionStatus・ImmSetCompositionFontA、体験版 4025)。入力文脈はスレッドで一つなので、WM_IME_NOTIFY はフォーカスのある
 * ウィンドウへ届く。フォーカスの無いとき (unfocused) と、隠れたウィンドウが活性になってフォーカスを得た後 (focused) に同じ順に替える。
 *
 * - main: フォーカスのあるウィンドウの手続きが受けた WM_IME_NOTIFY と、そのときの最後のエラーと状態。受けた後で最後のエラーを MARK にする。
 *   IMN_PRIVATE (0xF) は IME の製品ごとの知らせ (番号と中身は IME が決める) なので書かない。
 * - result・error: API の答えと最後のエラー (前に MARK にする)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char italic;
    unsigned char underline;
    unsigned char strike;
    unsigned char charset;
    unsigned char out_precision;
    unsigned char clip_precision;
    unsigned char quality;
    unsigned char pitch;
    char face[32];
} LOGFONTA;

IMPORT BOOL WINAPI SetWindowPos(HWND hwnd, HWND after, int x, int y, int cx, int cy, UINT flags);
IMPORT HANDLE WINAPI LoadMenuA(HINSTANCE instance, LPCSTR name);
IMPORT HWND WINAPI GetFocus(void);
IMPORT HANDLE WINAPI ImmGetContext(HWND hwnd);
IMPORT BOOL WINAPI ImmReleaseContext(HWND hwnd, HANDLE context);
IMPORT BOOL WINAPI ImmSetOpenStatus(HANDLE context, BOOL open);
IMPORT BOOL WINAPI ImmGetOpenStatus(HANDLE context);
IMPORT BOOL WINAPI ImmGetConversionStatus(HANDLE context, DWORD *conversion, DWORD *sentence);
IMPORT BOOL WINAPI ImmSetConversionStatus(HANDLE context, DWORD conversion, DWORD sentence);
IMPORT BOOL WINAPI ImmSetCompositionFontA(HANDLE context, LOGFONTA *font);

#define MARK 1234u
#define CLASS_NAME "SakeImeStatus"
#define WM_IME_NOTIFY 0x0282u
#define IMN_PRIVATE 0x000Fu
#define GWL_WNDPROC (-4)
#define SHIFTJIS_CHARSET 128

static HWND window;
static HWND edit;

static void put_value(DWORD value) {
    put(" ");
    if (value >= 0x10000u) {
        put("big");
    } else {
        put_hex(value);
    }
}

static void put_message(const char *who, UINT msg, WPARAM wparam, LPARAM lparam) {
    put("  ");
    put(who);
    put(" ");
    put_hex(msg);
    put_value(wparam);
    put_value((DWORD)lparam);
    put("\r\n");
}

static LRESULT CALLBACK main_proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    DWORD conversion = 0;
    DWORD sentence = 0;
    DWORD error = GetLastError();
    HANDLE context;
    if (msg == WM_IME_NOTIFY && wparam != IMN_PRIVATE) {
        put_message("main", msg, wparam, lparam);
        line("    error", error);
        context = ImmGetContext(hwnd);
        line("    open", (DWORD)ImmGetOpenStatus(context));
        ImmGetConversionStatus(context, &conversion, &sentence);
        line("    conversion", conversion);
        line("    sentence", sentence);
        ImmReleaseContext(hwnd, context);
        SetLastError(MARK);
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

static void mark(const char *name) {
    put(name);
    put("\r\n");
    SetLastError(MARK);
}

static void result(DWORD value) {
    DWORD error = GetLastError();
    put("  result");
    put_value(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void fill(LOGFONTA *font, LONG weight) {
    static const char face[] = "\x82\x6C\x82\x72 \x83\x53\x83\x56\x83\x62\x83\x4E";
    DWORD i;
    unsigned char *at = (unsigned char *)font;
    for (i = 0; i < sizeof *font; i++) {
        ((volatile unsigned char *)at)[i] = 0;
    }
    font->height = 16;
    font->weight = weight;
    font->charset = SHIFTJIS_CHARSET;
    for (i = 0; i < sizeof face; i++) {
        font->face[i] = face[i];
    }
}

static void conversion(const char *name, HANDLE context) {
    DWORD conversion = 0x5555u;
    DWORD sentence = 0x5555u;
    mark(name);
    result((DWORD)ImmGetConversionStatus(context, &conversion, &sentence));
    line("  conversion", conversion);
    line("  sentence", sentence);
}

/* 開閉・フォント・変換の状態を一通り替える。 */
static void status(const char *name, HANDLE context) {
    LOGFONTA logical;
    put(name);
    put("\r\n");
    mark("get_open");
    result((DWORD)ImmGetOpenStatus(context));
    mark("open");
    result((DWORD)ImmSetOpenStatus(context, 1));
    mark("get_open.after");
    result((DWORD)ImmGetOpenStatus(context));
    mark("open.again");
    result((DWORD)ImmSetOpenStatus(context, 1));
    mark("open.two");
    result((DWORD)ImmSetOpenStatus(context, 2));
    mark("get_open.two");
    result((DWORD)ImmGetOpenStatus(context));
    fill(&logical, 400);
    mark("font");
    result((DWORD)ImmSetCompositionFontA(context, &logical));
    mark("font.again");
    result((DWORD)ImmSetCompositionFontA(context, &logical));
    conversion("get_conversion", context);
    mark("set_conversion.same");
    result((DWORD)ImmSetConversionStatus(context, 0x19, 8));
    mark("set_conversion.conversion");
    result((DWORD)ImmSetConversionStatus(context, 0, 8));
    conversion("get_conversion.conversion", context);
    mark("set_conversion.sentence");
    result((DWORD)ImmSetConversionStatus(context, 0, 0));
    conversion("get_conversion.sentence", context);
    mark("set_conversion.both");
    result((DWORD)ImmSetConversionStatus(context, 0x19, 8));
    conversion("get_conversion.both", context);
    mark("close");
    result((DWORD)ImmSetOpenStatus(context, 0));
    mark("close.again");
    result((DWORD)ImmSetOpenStatus(context, 0));
    mark("get_open.closed");
    result((DWORD)ImmGetOpenStatus(context));
}

void entry(void) {
    WNDCLASSA wc;
    LOGFONTA logical;
    HINSTANCE instance = GetModuleHandleA(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imestatus: start\r\n");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    window = CreateWindowExA(0, CLASS_NAME, "edit", 0x86CA0000u, 0, 0, 800, 600, NULL, LoadMenuA(instance, "SAKEIMESTATUS"), instance, NULL);
    SetWindowLongA(window, GWL_WNDPROC, (LONG)main_proc);
    status("unfocused", ImmGetContext(window));
    /* 隠れたまま活性にしてフォーカスを移す (体験版 4025 の始め)。 */
    line("pos", (DWORD)SetWindowPos(window, (HWND)-2, 104, 54, 816, 640, 0));
    line("focus", GetFocus() == window);
    edit = CreateWindowExA(0, "edit", NULL, 0x40010000u, 0x11A, 0x108, 0xEC, 0x14, window, (HMENU)0x64, instance, NULL);
    line("same", ImmGetContext(edit) == ImmGetContext(window));
    status("focused", ImmGetContext(edit));
    fill(&logical, 400);
    mark("null.get_open");
    result((DWORD)ImmGetOpenStatus(NULL));
    mark("null.open");
    result((DWORD)ImmSetOpenStatus(NULL, 1));
    mark("null.font");
    result((DWORD)ImmSetCompositionFontA(NULL, &logical));
    mark("null.set_conversion");
    result((DWORD)ImmSetConversionStatus(NULL, 0x19, 8));
    conversion("null.get_conversion", NULL);
    mark("destroy");
    result((DWORD)DestroyWindow(window));
    put("imestatus: exit\r\n");
    ExitProcess(42);
}
