/*
 * kernel32 の FatalAppExitA・FatalAppExitW の縦断シナリオ。知らせを出してプロセスを終わらせ、戻らない。
 *
 * 同じ実行ファイルを引数 "a" か "w" で子として起こし、親は終わるまで待って終了コードを書く。待っても終わらなければ
 * 終わらせる。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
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

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT BOOL WINAPI TerminateProcess(HANDLE process, DWORD code);
IMPORT void WINAPI FatalAppExitA(DWORD action, LPCSTR text);
IMPORT void WINAPI FatalAppExitW(DWORD action, const unsigned short *text);

IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI Sleep(DWORD milliseconds);
IMPORT BOOL WINAPI EnumWindows(BOOL (WINAPI *each)(HANDLE window, LPVOID data), LPVOID data);
IMPORT int WINAPI GetClassNameA(HANDLE window, char *name, int room);
IMPORT int WINAPI GetWindowTextA(HANDLE window, char *text, int room);
IMPORT BOOL WINAPI IsWindowVisible(HANDLE window);
IMPORT BOOL WINAPI EnumChildWindows(HANDLE window, BOOL (WINAPI *each)(HANDLE window, LPVOID data), LPVOID data);
IMPORT BOOL WINAPI PostMessageA(HANDLE window, DWORD message, DWORD wide, DWORD value);

static void shown(HANDLE window) {
    static char text[200];
    static char name[100];
    name[0] = 0;
    text[0] = 0;
    GetClassNameA(window, name, sizeof name);
    GetWindowTextA(window, text, sizeof text);
    put("  ");
    put(name);
    put(" [");
    put(text);
    put("]\r\n");
}

static BOOL WINAPI part(HANDLE window, LPVOID data) {
    (void)data;
    shown(window);
    line("   click", (DWORD)PostMessageA(window, 0x00F5 /* BM_CLICK */, 0, 0));
    line("   error", GetLastError());
    return TRUE;
}

static BOOL WINAPI dialog(HANDLE window, LPVOID data) {
    static char name[100];
    (void)data;
    GetClassNameA(window, name, sizeof name);
    if (IsWindowVisible(window) && name[0] == '#' && name[1] == '3') {
        shown(window);
        EnumChildWindows(window, part, NULL);
        line("  command", (DWORD)PostMessageA(window, 0x0111 /* WM_COMMAND */, 1 /* IDOK */, 0));
        line("  close", (DWORD)PostMessageA(window, 0x0010 /* WM_CLOSE */, 0, 0));
    }
    return TRUE;
}

static void run(const char *name, char letter) {
    static char command[400];
    static const char words[] = "\" ";
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    DWORD code = 0;
    DWORD at;
    DWORD i;
    command[0] = '"';
    at = 1 + GetModuleFileNameA(NULL, command + 1, 300);
    for (i = 0; i < 2; i++) {
        command[at++] = words[i];
    }
    command[at++] = letter;
    command[at] = 0;
    startup.cb = sizeof startup;
    put(name);
    put("\r\n");
    line(" created", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info));
    line(" early", WaitForSingleObject(info.process, 3000));
    EnumWindows(dialog, NULL);
    line(" wait", WaitForSingleObject(info.process, 10000));
    GetExitCodeProcess(info.process, &code);
    line(" code", code);
    if (code == 259) {
        TerminateProcess(info.process, 1);
    }
}

void entry(void) {
    static const unsigned short wide[] = {'f', 'a', 't', 'a', 'l', 0};
    const char *text = GetCommandLineA();
    DWORD end = length(text);
    if (end > 2 && text[end - 2] == ' ' && text[end - 1] == 'a') {
        FatalAppExitA(0, "fatal");
        ExitProcess(5);
    }
    if (end > 2 && text[end - 2] == ' ' && text[end - 1] == 'w') {
        FatalAppExitW(0, wide);
        ExitProcess(5);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fatalapp: start\r\n");
    run("ansi", 'a');
    run("wide", 'w');
    put("fatalapp: end\r\n");
    ExitProcess(42);
}
