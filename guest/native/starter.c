/* 標準入力の一行ずつをコマンド行として順に起こし、終わるたびに `.` の行を標準出力へ書く。標準入力が閉じれば終わる。
 *
 * ゲストの起こし手。Windows は、前面の窓を取る権利を、起こしたプロセスから起こされたプロセスへ渡す。CI の道具の親を辿ると、前面にあるコンソールの
 * 持ち主に行き着くので、道具が直に起こしたゲストは前面になり、入力 (マウスの位置で決まるもの) が届いて、run ごとに答えが変わる。権利は、
 * 入力を受けたプロセスが現れると、窓を扱うプロセスから消える (2026-12-24 に CI の windows-2025 で、親の並びと user32 の有無を変えて測った)。
 * そこで、初めに自分をもう一つ起こして終わり (親の並びが切れる)、その二つ目が、ゲストを一つずつ起こす短命の道具の親になる。user32 を使うのは、
 * 窓を扱うプロセスとして権利を失うため。 */
#include "../win.h"

typedef struct {
    DWORD size;
    char *reserved, *desktop, *title;
    DWORD place[8];
    unsigned short show, more;
    void *bytes;
    HANDLE input, output, error;
} STARTUPINFOA;
typedef struct {
    HANDLE process, thread;
    DWORD process_id, thread_id;
} PROCESS_INFORMATION;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR image, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, LPCSTR directory, STARTUPINFOA *startup, PROCESS_INFORMATION *made);
IMPORT int WINAPI GetSystemMetrics(int index);

#define STD_INPUT_HANDLE ((DWORD)-10)

static char line[2048];

/* line を起こす。起こせなければ、その理由の番号で終わる。 */
static HANDLE start(void) {
    static STARTUPINFOA startup;
    static PROCESS_INFORMATION made;
    startup.size = sizeof startup;
    if (!CreateProcessA(NULL, line, NULL, NULL, TRUE, 0, NULL, NULL, &startup, &made)) {
        ExitProcess(GetLastError());
    }
    CloseHandle(made.thread);
    return made.process;
}

void entry(void) {
    const char *own = GetCommandLineA();
    DWORD at = 0, count = 0;
    while (own[at] != 0 && at < sizeof line - 3) {
        line[at] = own[at];
        at++;
    }
    if (at == 0 || line[at - 1] != '+') {
        line[at] = ' ';
        line[at + 1] = '+';
        start();
        ExitProcess(0);
    }
    GetSystemMetrics(0);
    for (at = 0; ReadFile(GetStdHandle(STD_INPUT_HANDLE), line + at, 1, &count, NULL) && count == 1;) {
        if (line[at] != '\n') {
            at += at < sizeof line - 1;
            continue;
        }
        line[at] = 0;
        at = 0;
        HANDLE process = start();
        WaitForSingleObject(process, INFINITE);
        CloseHandle(process);
        WriteFile(GetStdHandle(STD_OUTPUT_HANDLE), ".\n", 2, &count, NULL);
    }
    ExitProcess(0);
}
