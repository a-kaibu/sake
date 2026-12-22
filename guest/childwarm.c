/*
 * 一度だけの準備がプロセスごとであることのゲスト。shlwapi の IsOS(0x0E) は、プロセスで初めの呼び出しだけが最後のエラーを
 * 0 にする。親が二度呼んだ後で同じ実行ファイルを引数 "child" で子として起こし、子の初めの呼び出しと二度目の呼び出しの後の
 * 最後のエラーを終了コードで受け取る。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "user.h"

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
IMPORT BOOL WINAPI IsOS(DWORD kind);

#define MARK 1234u
#define OS_FASTUSERSWITCHING 0x0Eu
#define TAIL " child"

static char self[260];
static char command[300];

static DWORD error_after(void) {
    SetLastError(MARK);
    IsOS(OS_FASTUSERSWITCHING);
    return GetLastError();
}

static void line_hex(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

void entry(void) {
    LPCSTR line = GetCommandLineA();
    DWORD len = length(line);
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION child = {0};
    DWORD code = 0;
    DWORD at;
    DWORD i;
    /* 引数の終わりが "child" なら子。 */
    if (len > sizeof(TAIL) && line[len - 6] == ' ' && line[len - 5] == 'c' && line[len - 1] == 'd') {
        DWORD first = error_after();
        ExitProcess(first << 16 | error_after());
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("childwarm: start\r\n");
    line_hex("parent.first", error_after());
    line_hex("parent.second", error_after());
    at = 0;
    len = GetModuleFileNameA(NULL, self, sizeof(self));
    command[at++] = '"';
    for (i = 0; i < len; i++) {
        command[at++] = self[i];
    }
    command[at++] = '"';
    for (i = 0; TAIL[i] != 0; i++) {
        command[at++] = TAIL[i];
    }
    command[at] = 0;
    startup.cb = sizeof(startup);
    line_hex("create", (DWORD)CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &child));
    WaitForSingleObject(child.process, 0xFFFFFFFFu);
    GetExitCodeProcess(child.process, &code);
    line_hex("child", code);
    line_hex("parent.third", error_after());
    put("childwarm: end\r\n");
    ExitProcess(42);
}
