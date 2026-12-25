/*
 * 書体の字を読む準備は Windows のプロセスの外 (書体の貯え) に残るので、最後のエラーが前に何を読んだ機械かで変わらないように、測る前に自分を
 * もう一つ起こして同じことをさせる。
 */
#ifndef SAKE_GUEST_DWWARM_H
#define SAKE_GUEST_DWWARM_H

typedef struct {
    DWORD size;
    DWORD unused[16];
} STARTUPINFOA;
typedef struct {
    HANDLE process, thread;
    DWORD process_id, thread_id;
} PROCESS_INFORMATION;
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *name, DWORD size);
IMPORT BOOL WINAPI CreateProcessA(LPCSTR image, char *command, void *process, void *thread, BOOL inherit, DWORD flags, void *environment, LPCSTR directory, STARTUPINFOA *startup, PROCESS_INFORMATION *made);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

/* `argument` を付けて自分を起こし、終わるのを待つ。終了コードを `code` に入れる。起こせなければ FALSE。 */
static inline BOOL run_self(const char *argument, DWORD *code) {
    static char command[0x400];
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION made;
    DWORD i, length;
    command[0] = '"';
    length = 1 + GetModuleFileNameA(NULL, command + 1, sizeof command - 32);
    command[length++] = '"';
    command[length++] = ' ';
    command[length++] = '#';
    for (i = 0; argument[i]; i++) {
        command[length++] = argument[i];
    }
    command[length] = 0;
    startup.size = sizeof startup;
    if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &made)) {
        return FALSE;
    }
    WaitForSingleObject(made.process, INFINITE);
    GetExitCodeProcess(made.process, code);
    CloseHandle(made.thread);
    CloseHandle(made.process);
    return TRUE;
}
/* [`run_self`] で起こされたときの引数。起こされていなければ NULL。 */
static inline const char *self_argument(void) {
    const char *command = GetCommandLineA();
    DWORD i;
    for (i = 0; command[i]; i++) {
        if (command[i] == ' ' && command[i + 1] == '#') {
            return command + i + 2;
        }
    }
    return NULL;
}

#endif
