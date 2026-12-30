/*
 * x64 の imm32 の状態の関数。自分のウィンドウの既定の入力文脈へ開閉と変換の状態を書いて読み、既定の IME のウィンドウを尋ねる。
 * NULL の入力文脈の ImmSetCompositionFontA は FALSE と ERROR_INVALID_HANDLE。各行は答えと最後のエラー (前に 1234 にする)。
 */
#include "out.h"
#include "user.h"

typedef struct {
    LONG height;
    LONG width;
    LONG escapement;
    LONG orientation;
    LONG weight;
    unsigned char rest[8];
    char face[32];
} LOGFONTA;

IMPORT HANDLE WINAPI ImmGetContext(HWND window);
IMPORT BOOL WINAPI ImmReleaseContext(HWND window, HANDLE context);
IMPORT BOOL WINAPI ImmSetOpenStatus(HANDLE context, BOOL open);
IMPORT BOOL WINAPI ImmGetOpenStatus(HANDLE context);
IMPORT BOOL WINAPI ImmSetConversionStatus(HANDLE context, DWORD conversion, DWORD sentence);
IMPORT BOOL WINAPI ImmGetConversionStatus(HANDLE context, DWORD *conversion, DWORD *sentence);
IMPORT BOOL WINAPI ImmSetCompositionFontA(HANDLE context, LOGFONTA *font);
IMPORT HWND WINAPI ImmGetDefaultIMEWnd(HWND window);

static LOGFONTA font = {16, 0, 0, 0, 400, {0}, "Arial"};

static void row(const char *name, DWORD result) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(result);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(1234);
}

void entry(void) {
    HWND window;
    HANDLE context;
    DWORD conversion = 0x5A5A5A5A, sentence = 0x5A5A5A5A;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64immstatus: start\r\n");
    window = CreateWindowExA(0, "STATIC", "ime", 0, 0, 0, 320, 240, NULL, NULL, GetModuleHandleA(NULL), NULL);
    context = ImmGetContext(window);
    SetLastError(1234);
    row("open", (DWORD)ImmGetOpenStatus(context));
    row("set.open", (DWORD)ImmSetOpenStatus(context, TRUE));
    row("open", (DWORD)ImmGetOpenStatus(context));
    row("set.conversion", (DWORD)ImmSetConversionStatus(context, 0x19, 8));
    row("conversion", (DWORD)ImmGetConversionStatus(context, &conversion, &sentence));
    put("values=");
    put_hex(conversion);
    put(" ");
    put_hex(sentence);
    put("\r\n");
    row("font.null", (DWORD)ImmSetCompositionFontA(NULL, &font));
    row("default", ImmGetDefaultIMEWnd(window) != NULL);
    ImmReleaseContext(window, context);
    put("x64immstatus: exit\r\n");
    ExitProcess(42);
}
