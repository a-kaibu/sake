/*
 * GDI+ の起動と終わりの縦断シナリオ (gdiplus の GdiplusStartup・GdiplusShutdown)。体験版 47d8 (BGI) は版 1、呼び戻しなしで
 * 起動し、出力の構造は渡さない。
 *
 * - <名前>: 戻り値 (Status)、印が 0 でないか、最後のエラー。印は呼ぶ前に 0xCCCCCCCC で埋める。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD version;
    LPVOID callback;
    BOOL suppress_thread;
    BOOL suppress_codecs;
} INPUT;

typedef struct {
    LPVOID hook;
    LPVOID unhook;
} OUTPUT;

IMPORT DWORD WINAPI GdiplusStartup(DWORD *token, const INPUT *input, OUTPUT *output);
IMPORT void WINAPI GdiplusShutdown(DWORD token);

#define MARK 1234u

static DWORD start(const char *name, DWORD version, BOOL thread, BOOL codecs, OUTPUT *output) {
    INPUT input;
    DWORD token = 0xCCCCCCCCu;
    DWORD got;
    DWORD error;
    input.version = version;
    input.callback = NULL;
    input.suppress_thread = thread;
    input.suppress_codecs = codecs;
    SetLastError(MARK);
    got = GdiplusStartup(&token, &input, output);
    error = GetLastError();
    put(name);
    put(" status=");
    put_hex(got);
    put(" token=");
    if (token == 0 || token == 0xCCCCCCCCu) {
        put_hex(token);
    } else {
        put("set");
    }
    put(" error=");
    put_hex(error);
    put("\r\n");
    return token;
}

static void stop(const char *name, DWORD token) {
    SetLastError(MARK);
    GdiplusShutdown(token);
    line(name, GetLastError());
}

void entry(void) {
    DWORD first, second, third;
    DWORD token = 0xCCCCCCCCu;
    OUTPUT output = {(LPVOID)1, (LPVOID)1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("gdipstart: start\r\n");
    SetLastError(MARK);
    line("null_input", GdiplusStartup(&token, NULL, NULL));
    line("null_input.error", GetLastError());
    line("null_input.token", token);
    start("version0", 0, FALSE, FALSE, NULL);
    start("version2", 2, FALSE, FALSE, NULL);
    start("version3", 3, FALSE, FALSE, NULL);
    start("version4", 4, FALSE, FALSE, NULL);
    start("version_most", 0xFFFFFFFFu, FALSE, FALSE, NULL);
    start("suppress_no_output", 1, TRUE, FALSE, NULL);
    first = start("first", 1, FALSE, FALSE, NULL);
    second = start("second", 1, FALSE, FALSE, NULL);
    line("differs", first != second);
    stop("zero.running", 0);
    third = start("no_codecs", 1, FALSE, TRUE, NULL);
    stop("third.stopped", third);
    stop("second.stopped", second);
    stop("first.stopped", first);
    first = start("restart", 1, FALSE, FALSE, &output);
    line("restart.hook", output.hook == (LPVOID)1 ? 1u : (output.hook == NULL ? 0u : 2u));
    line("restart.unhook", output.unhook == (LPVOID)1 ? 1u : (output.unhook == NULL ? 0u : 2u));
    stop("restart.stopped", first);
    stop("zero.stopped", 0);
    first = start("no_codecs_first", 1, FALSE, TRUE, NULL);
    stop("no_codecs_first.stopped", first);
    put("gdipstart: exit\r\n");
    ExitProcess(42);
}
