/*
 * 読み出しを待つスレッドがある間にプロセスが終了する。
 *
 * 完了の遅れを制御できる偽のホストで使う。実機ではファイルの読み出しがすぐ終わるので、
 * 出力の順序が決まらず、Windows との比較には使わない。
 */
#include "win.h"

static HANDLE out;
static HANDLE file;

static DWORD length(const char *text) {
    DWORD n = 0;
    while (text[n] != 0) {
        n++;
    }
    return n;
}

static void put(const char *text) {
    DWORD written = 0;
    WriteFile(out, text, length(text), &written, NULL);
}

static DWORD WINAPI reader(LPVOID parameter) {
    char buffer[16];
    DWORD count = 0;
    (void)parameter;
    ReadFile(file, buffer, sizeof buffer, &count, NULL);
    put("reader: returned\r\n");
    return 0;
}

void entry(void) {
    HANDLE event, thread;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    file = CreateFileA("data.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    thread = CreateThread(NULL, 0, reader, NULL, 0, NULL);
    put(thread != NULL ? "main: started\r\n" : "main: no thread\r\n");
    WaitForSingleObject(event, 10);
    put("main: exit\r\n");
    ExitProcess(3);
}
