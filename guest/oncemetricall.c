/*
 * GetSystemMetrics の、プロセスで最初の呼び出しの番号ごとの縦断シナリオ (体験版 35b2 は SM_XVIRTUALSCREEN から呼ぶ)。
 *
 * 番号ごとに自分をもう一つ起こす。子は user32 の他の関数を呼ばずに、最後のエラーを 1234 にしてその番号を二度、続けて
 * SM_MIDEASTENABLED と SM_CXSIZE を呼び、それぞれの後の最後のエラーを終了コードに詰める (0 なら 0、1234 のままなら 1、他は 2)。
 * 値が実行ごとに変わる 0x5D は呼ばない。
 */
#include "out.h"

typedef struct {
    DWORD size;
    void *reserved, *desktop, *title;
    DWORD x, y, width, height, columns, rows, fill, flags;
    unsigned short show, more_size;
    void *more;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process, thread;
    DWORD process_id, thread_id;
} PROCESS_INFORMATION;

IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT BOOL WINAPI CreateProcessA(const char *image, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, const char *directory, STARTUPINFOA *startup, PROCESS_INFORMATION *made);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

#define MARK 1234u
#define MARKER 0x1000u

static DWORD after(int index) {
    DWORD error;
    SetLastError(MARK);
    GetSystemMetrics(index);
    error = GetLastError();
    return error == 0 ? 0u : error == MARK ? 1u : 2u;
}

static void child(int index) {
    DWORD first = after(index);
    DWORD again = after(index);
    DWORD clean = after(0x4A);
    DWORD size = after(0x1E);
    ExitProcess(MARKER | first << 6 | again << 4 | clean << 2 | size);
}

static DWORD run(int index) {
    static char command[0x400];
    static const char digits[] = "0123456789abcdef";
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION made;
    DWORD code = 0;
    DWORD length;
    int at;
    command[0] = '"';
    length = 1 + GetModuleFileNameA(NULL, command + 1, sizeof command - 16);
    command[length++] = '"';
    command[length++] = ' ';
    command[length++] = '#';
    for (at = 0; at < 8; at++) {
        command[length++] = digits[(DWORD)index >> (28 - 4 * at) & 15u];
    }
    command[length] = 0;
    startup.size = sizeof startup;
    if (!CreateProcessA(NULL, command, NULL, NULL, 0, 0, NULL, NULL, &startup, &made)) {
        return GetLastError();
    }
    WaitForSingleObject(made.process, INFINITE);
    GetExitCodeProcess(made.process, &code);
    CloseHandle(made.thread);
    CloseHandle(made.process);
    return code;
}

void entry(void) {
    const char *command = GetCommandLineA();
    int index;
    while (*command != 0 && *command != '#') {
        command++;
    }
    if (*command == '#') {
        DWORD value = 0;
        for (command++; *command != 0; command++) {
            value = value << 4 | (DWORD)(*command <= '9' ? *command - '0' : *command - 'a' + 10);
        }
        child((int)value);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncemetricall: start\r\n");
    for (index = -1; index <= 0x61; index++) {
        if (index == 0x5D) {
            continue;
        }
        put("first ");
        put_hex((DWORD)index);
        line("", run(index));
    }
    for (index = 0x1000; index <= 0x2005; index += index == 0x1000 ? 0x1000 : 1) {
        put("first ");
        put_hex((DWORD)index);
        line("", run(index));
    }
    put("oncemetricall: end\r\n");
    ExitProcess(42);
}
