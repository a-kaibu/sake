/*
 * 閉じると消えるファイル (FILE_FLAG_DELETE_ON_CLOSE) を、閉じずにプロセスが終わったときの縦断シナリオ。同じ実行ファイルを引数 "child" で
 * 子として起こし、子は親の作ったファイルを閉じると消えるファイルとして開いたまま終わる。親は、名前の消えたことと、見張る通知の合図を見る。
 *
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

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI RemoveDirectoryA(LPCSTR name);
IMPORT HANDLE WINAPI FindFirstChangeNotificationA(LPCSTR path, BOOL subtree, DWORD filter);
IMPORT BOOL WINAPI FindCloseChangeNotification(HANDLE handle);

#define SENTINEL 0x1234u
#define BAD ((HANDLE)-1)
#define DIR "sake_closeexit"
#define NAME DIR "\\left"

static void name_state(const char *what) {
    DWORD attributes;
    SetLastError(SENTINEL);
    attributes = GetFileAttributesA(NAME);
    put(what);
    line("", attributes);
    line(" error", GetLastError());
}

static void child(void) {
    HANDLE file = CreateFileA(NAME, GENERIC_READ, 7, NULL, 3, 0x04000080u, NULL);
    ExitProcess(file != BAD ? 7 : 8);
}

void entry(void) {
    static char command[400];
    static const char words[] = "\" child";
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION info = {0};
    const char *text = GetCommandLineA();
    DWORD end = length(text);
    DWORD code = 0;
    DWORD at;
    DWORD i;
    HANDLE watch;
    if (end > 6 && text[end - 6] == ' ' && text[end - 5] == 'c' && text[end - 1] == 'd') {
        child();
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CreateDirectoryA(DIR, NULL);
    CloseHandle(CreateFileA(NAME, GENERIC_WRITE, 0, NULL, 2, 0x80, NULL));
    name_state("before");
    watch = FindFirstChangeNotificationA(DIR, FALSE, 1);
    line("quiet", WaitForSingleObject(watch, 200));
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
    line("signal", WaitForSingleObject(watch, 5000));
    name_state("after");
    FindCloseChangeNotification(watch);
    line("empty", (DWORD)RemoveDirectoryA(DIR));
    /* 自分で開いたまま終わる。 */
    CreateFileA("closeexit.tmp", GENERIC_READ, 7, NULL, 2, 0x04000080u, NULL);
    ExitProcess(42);
}
