/*
 * 親と子が一つのコンソールを使うことの縦断シナリオ (kernel32 の SetConsoleCP・SetConsoleOutputCP)。親が変えたコードページは子に見え、
 * 子が変えたコードページは子が終わった後の親に見える。
 *
 * 同じ実行ファイルを引数 "child" で子として起こす。子は見えたコードページを確かめて変え、合っていれば終了コード 7 で終わる。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD cb;
    LPCSTR reserved;
    LPCSTR desktop;
    LPCSTR title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill, flags;
    unsigned short show, reserved2;
    unsigned char *reserved3;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

IMPORT DWORD WINAPI GetConsoleCP(void);
IMPORT DWORD WINAPI GetConsoleOutputCP(void);
IMPORT BOOL WINAPI SetConsoleCP(DWORD page);
IMPORT BOOL WINAPI SetConsoleOutputCP(DWORD page);
IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

static void pages(const char *when) {
    put(when);
    put("\r\n");
    line(" input", GetConsoleCP());
    line(" output", GetConsoleOutputCP());
}

static void child(void) {
    DWORD seen = GetConsoleCP() == 850 && GetConsoleOutputCP() == 1252;
    SetConsoleCP(65001);
    SetConsoleOutputCP(932);
    ExitProcess(seen ? 7 : 8);
}

void entry(void) {
    static char command[400];
    static const char words[] = "\" child";
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    const char *text = GetCommandLineA();
    DWORD end = length(text);
    DWORD input;
    DWORD output;
    DWORD code = 0;
    DWORD at;
    DWORD i;
    if (end > 6 && text[end - 6] == ' ' && text[end - 5] == 'c' && text[end - 1] == 'd') {
        child();
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    input = GetConsoleCP();
    output = GetConsoleOutputCP();
    SetConsoleCP(850);
    SetConsoleOutputCP(1252);
    pages("before");
    command[0] = '"';
    at = 1 + GetModuleFileNameA(NULL, command + 1, 300);
    for (i = 0; i < sizeof words; i++) {
        command[at++] = words[i];
    }
    startup.cb = sizeof startup;
    line("child", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info));
    WaitForSingleObject(info.process, 10000);
    GetExitCodeProcess(info.process, &code);
    line(" code", code);
    pages("after");
    SetConsoleCP(input);
    SetConsoleOutputCP(output);
    ExitProcess(42);
}
