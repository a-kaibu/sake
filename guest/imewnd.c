/*
 * 既定の IME のウィンドウの縦断シナリオ (user32 の WINNLSEnableIME と imm32 の ImmGetDefaultIMEWnd・ImmSetOpenStatus・
 * ImmSetConversionStatus)。Softpal の PAL.dll は、WM_CREATE で WINNLSEnableIME(ウィンドウ, FALSE) を呼び、既定の IME の
 * ウィンドウへ WM_IME_CONTROL (IMC_CLOSESTATUSWINDOW) を送る。WM_DESTROY の前では IMC_OPENSTATUSWINDOW と TRUE で戻す。
 *
 * - msg: ウィンドウの手続きに届いたメッセージ (番号・引数・前のエラー)。
 * - 他の行: 関数の答えと、最後のエラー (前に 1234 にする)。ハンドルは名前で書く (null・same・other)。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

IMPORT HANDLE WINAPI ImmGetContext(HWND hwnd);
IMPORT BOOL WINAPI ImmReleaseContext(HWND hwnd, HANDLE context);
IMPORT HWND WINAPI ImmGetDefaultIMEWnd(HWND hwnd);
IMPORT BOOL WINAPI ImmSetOpenStatus(HANDLE context, BOOL open);
IMPORT BOOL WINAPI ImmSetConversionStatus(HANDLE context, DWORD conversion, DWORD sentence);
IMPORT BOOL WINAPI ShowWindow(HWND hwnd, int show);
IMPORT HWND WINAPI SetFocus(HWND hwnd);
IMPORT BOOL WINAPI WINNLSEnableIME(HWND hwnd, BOOL enable);

#define MARK 1234u
#define CLASS_NAME "SakeImeWnd"
#define WM_IME_SETCONTEXT 0x0281u
#define WM_IME_CONTROL 0x0283u
#define WM_IME_REQUEST 0x0288u
#define IMC_CLOSESTATUSWINDOW 0x21u
#define IMC_OPENSTATUSWINDOW 0x22u

/* 書くメッセージ (0 は書かない、1 は全て、2 は IME のメッセージだけ。前面を取れるかで変わる活性化のメッセージを除く)。 */
static int logging;
static HWND first;

static void value(const char *name, DWORD answer) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void handle(const char *name, HWND answer) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put(answer == NULL ? "null" : answer == first ? "same" : "other");
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void enable(const char *name, HWND hwnd, BOOL on) {
    SetLastError(MARK);
    value(name, (DWORD)WINNLSEnableIME(hwnd, on));
}

static HWND default_window(const char *name, HWND hwnd) {
    HWND answer;
    SetLastError(MARK);
    answer = ImmGetDefaultIMEWnd(hwnd);
    handle(name, answer);
    return answer;
}

static void control(const char *name, HWND ime, WPARAM what) {
    SetLastError(MARK);
    value(name, (DWORD)SendMessageA(ime, WM_IME_CONTROL, what, 0));
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    if (logging == 1 || (logging == 2 && msg >= WM_IME_SETCONTEXT && msg <= WM_IME_REQUEST)) {
        DWORD error = GetLastError();
        put("  msg=");
        put_hex(msg);
        put(" wparam=");
        put_hex((DWORD)wparam);
        put(" lparam=");
        put_hex((DWORD)lparam);
        put(" error=");
        put_hex(error);
        put("\r\n");
        SetLastError(error);
    }
    if (msg == 0x0001 && first == NULL) {
        HWND ime;
        logging = 1;
        enable("create.disable", hwnd, FALSE);
        SetLastError(MARK);
        ime = ImmGetDefaultIMEWnd(hwnd);
        first = ime;
        handle("create.default", ime);
        control("create.close", ime, IMC_CLOSESTATUSWINDOW);
        logging = 0;
        return 0;
    }
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    WNDCLASSA wc;
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND hwnd, second, ime;
    HANDLE context;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("imewnd: start\r\n");
    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = CLASS_NAME;
    RegisterClassA(&wc);
    hwnd = CreateWindowExA(0, CLASS_NAME, "ime", 0x80000000u, 0, 0, 320, 240, NULL, NULL, instance, NULL);
    logging = 1;
    ime = default_window("default", hwnd);
    default_window("default.null", NULL);
    default_window("default.missing", (HWND)0x00DEAD00);
    enable("disable.again", hwnd, FALSE);
    enable("enable", hwnd, TRUE);
    enable("enable.again", hwnd, TRUE);
    enable("enable.null", NULL, TRUE);
    enable("disable.null", NULL, FALSE);
    enable("enable.missing", (HWND)0x00DEAD00, TRUE);
    SetLastError(MARK);
    context = ImmGetContext(hwnd);
    value("context.null", context == NULL);
    SetLastError(MARK);
    value("open", (DWORD)ImmSetOpenStatus(context, TRUE));
    SetLastError(MARK);
    value("convert", (DWORD)ImmSetConversionStatus(context, 0x19, 8));
    SetLastError(MARK);
    value("close", (DWORD)ImmSetOpenStatus(context, FALSE));
    SetLastError(MARK);
    value("close.again", (DWORD)ImmSetOpenStatus(context, FALSE));
    SetLastError(MARK);
    value("open.null", (DWORD)ImmSetOpenStatus(NULL, TRUE));
    ImmReleaseContext(hwnd, context);
    second = CreateWindowExA(0, CLASS_NAME, "ime", 0x80000000u, 0, 0, 320, 240, NULL, NULL, instance, NULL);
    default_window("second.default", second);
    control("show.close", ime, IMC_CLOSESTATUSWINDOW);
    control("show.open", ime, IMC_OPENSTATUSWINDOW);
    control("null.open", NULL, IMC_OPENSTATUSWINDOW);
    logging = 2;
    ShowWindow(second, 5);
    SetFocus(second);
    put("focused:\r\n");
    control("focus.close", ime, IMC_CLOSESTATUSWINDOW);
    control("focus.open", ime, IMC_OPENSTATUSWINDOW);
    enable("focus.disable", second, FALSE);
    enable("focus.other", hwnd, TRUE);
    enable("focus.other.off", hwnd, FALSE);
    control("off.close", ime, IMC_CLOSESTATUSWINDOW);
    control("off.open", ime, IMC_OPENSTATUSWINDOW);
    enable("focus.enable", second, TRUE);
    SetLastError(MARK);
    context = ImmGetContext(second);
    value("focus.context.null", context == NULL);
    SetLastError(MARK);
    value("focus.on", (DWORD)ImmSetOpenStatus(context, TRUE));
    SetLastError(MARK);
    value("focus.on.again", (DWORD)ImmSetOpenStatus(context, TRUE));
    SetLastError(MARK);
    value("focus.convert", (DWORD)ImmSetConversionStatus(context, 0x19, 8));
    SetLastError(MARK);
    value("focus.off", (DWORD)ImmSetOpenStatus(context, FALSE));
    SetLastError(MARK);
    value("focus.convert.off", (DWORD)ImmSetConversionStatus(context, 0, 0));
    ImmReleaseContext(second, context);
    enable("destroy.enable", hwnd, TRUE);
    logging = 0;
    DestroyWindow(second);
    DestroyWindow(hwnd);
    default_window("gone.default", hwnd);
    put("imewnd: exit\r\n");
    ExitProcess(42);
}
