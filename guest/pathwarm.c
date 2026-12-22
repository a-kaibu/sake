/*
 * shlwapi のパスの A の関数の、プロセスで初めの呼び出しが変える最後のエラーのゲスト。
 *
 * 関数ごとに自分を子として起こし、子は最後のエラーを 1234 にして空でない文字列でその関数を一度呼び、その後の最後のエラー (下の
 * 16 ビット) と、続けて呼んだ PathFindFileNameA の後の最後のエラー (上の 16 ビット) を終了コードで返す。`wide` の行は、先に
 * PathFindFileNameW を呼んだ後の A の初めの呼び出し。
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

typedef unsigned short WCH;
IMPORT BOOL WINAPI PathRemoveFileSpecA(char *path);
IMPORT char *WINAPI PathFindFileNameA(const char *path);
IMPORT WCH *WINAPI PathFindFileNameW(const WCH *path);
IMPORT char *WINAPI PathFindExtensionA(const char *path);
IMPORT char *WINAPI PathRemoveBackslashA(char *path);
IMPORT char *WINAPI PathAddBackslashA(char *path);
IMPORT void WINAPI PathStripPathA(char *path);
IMPORT BOOL WINAPI PathIsRelativeA(const char *path);
IMPORT BOOL WINAPI PathIsUNCA(const char *path);
IMPORT BOOL WINAPI PathIsRootA(const char *path);
IMPORT BOOL WINAPI PathStripToRootA(char *path);
IMPORT char *WINAPI PathSkipRootA(const char *path);
IMPORT char *WINAPI PathFindNextComponentA(const char *path);
IMPORT int WINAPI PathGetDriveNumberA(const char *path);
IMPORT void WINAPI PathRemoveExtensionA(char *path);
IMPORT BOOL WINAPI PathUnquoteSpacesA(char *path);
IMPORT void WINAPI PathRemoveBlanksA(char *path);
IMPORT BOOL WINAPI PathIsFileSpecA(const char *path);
IMPORT void WINAPI PathRemoveArgsA(char *path);
IMPORT char *WINAPI PathGetArgsA(const char *path);
IMPORT BOOL WINAPI PathIsUNCServerA(const char *path);
IMPORT BOOL WINAPI PathIsUNCServerShareA(const char *path);
IMPORT BOOL WINAPI PathQuoteSpacesA(char *path);
IMPORT BOOL WINAPI PathAddExtensionA(char *path, const char *extension);
IMPORT BOOL WINAPI PathRenameExtensionA(char *path, const char *extension);
IMPORT BOOL WINAPI PathCanonicalizeA(char *to, const char *path);
IMPORT char *WINAPI PathCombineA(char *to, const char *left, const char *right);
IMPORT BOOL WINAPI PathAppendA(char *path, const char *more);

#define MARK 1234u
#define FUNCTIONS 27u
#define TAIL " warm:"

static const char *const NAMES[FUNCTIONS] = {
    "PathRemoveFileSpecA", "PathFindFileNameA", "PathFindExtensionA", "PathRemoveBackslashA", "PathAddBackslashA", "PathStripPathA", "PathIsRelativeA", "PathIsUNCA",
    "PathIsRootA", "PathStripToRootA", "PathSkipRootA", "PathFindNextComponentA", "PathGetDriveNumberA", "PathRemoveExtensionA", "PathUnquoteSpacesA", "PathRemoveBlanksA",
    "PathIsFileSpecA", "PathRemoveArgsA", "PathGetArgsA", "PathIsUNCServerA", "PathIsUNCServerShareA", "PathQuoteSpacesA", "PathAddExtensionA", "PathRenameExtensionA",
    "PathCanonicalizeA", "PathCombineA", "PathAppendA",
};

/* 初めの三つは W の後の行もある。 */
static const char *const TEXTS[] = {
    "C:\\Windows\\win.ini", "a", "\\\\server\\share", "", "\\", "\\\\", "\\\\a", "\\\\a\\b\\c", "\\\\?\\C:\\a", "\\a", "C:", "C:\\", "C:a",
    ":a", ".", "..", "\"a b\"", "\"", "a\"", " a ", "a b", "a\\", "a.b", "\x83\x5C", "\x83\x5C\\a",
};
#define COUNT (sizeof(TEXTS) / sizeof(TEXTS[0]))
#define WIDE_TEXTS 3u

static char self[260];
static char command[300];
static char text[300];
static char target[300];
static const WCH WIDE[] = {'C', ':', '\\', 'a', 0};

static void load(char *to, const char *from) {
    while (*from != 0) {
        *to = *from;
        to++;
        from++;
    }
    *to = 0;
}

static void call(DWORD function) {
    switch (function) {
    case 0: PathRemoveFileSpecA(text); break;
    case 1: PathFindFileNameA(text); break;
    case 2: PathFindExtensionA(text); break;
    case 3: PathRemoveBackslashA(text); break;
    case 4: PathAddBackslashA(text); break;
    case 5: PathStripPathA(text); break;
    case 6: PathIsRelativeA(text); break;
    case 7: PathIsUNCA(text); break;
    case 8: PathIsRootA(text); break;
    case 9: PathStripToRootA(text); break;
    case 10: PathSkipRootA(text); break;
    case 11: PathFindNextComponentA(text); break;
    case 12: PathGetDriveNumberA(text); break;
    case 13: PathRemoveExtensionA(text); break;
    case 14: PathUnquoteSpacesA(text); break;
    case 15: PathRemoveBlanksA(text); break;
    case 16: PathIsFileSpecA(text); break;
    case 17: PathRemoveArgsA(text); break;
    case 18: PathGetArgsA(text); break;
    case 19: PathIsUNCServerA(text); break;
    case 20: PathIsUNCServerShareA(text); break;
    case 21: PathQuoteSpacesA(text); break;
    case 22: PathAddExtensionA(text, ".txt"); break;
    case 23: PathRenameExtensionA(text, ".txt"); break;
    case 24: PathCanonicalizeA(target, text); break;
    case 25: PathCombineA(target, "C:\\Windows", text); break;
    case 26: PathAppendA(text, "file"); break;
    default: break;
    }
}

/* 子: `kind` は文字列の番号 * 2 + (先に W を呼べば 1)。 */
static void child(DWORD function, DWORD kind) {
    DWORD first;
    load(text, TEXTS[kind / 2u]);
    if (kind % 2u != 0) {
        PathFindFileNameW(WIDE);
    }
    SetLastError(MARK);
    call(function);
    first = GetLastError();
    SetLastError(MARK);
    PathFindFileNameA("C:\\a");
    ExitProcess(GetLastError() << 16 | (first & 0xFFFFu));
}

static DWORD spawn(DWORD function, DWORD kind) {
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION started = {0};
    DWORD code = 0xFFFFFFFFu;
    DWORD at = 0;
    DWORD i;
    command[at++] = '"';
    for (i = 0; self[i] != 0; i++) {
        command[at++] = self[i];
    }
    command[at++] = '"';
    for (i = 0; TAIL[i] != 0; i++) {
        command[at++] = TAIL[i];
    }
    command[at++] = (char)('0' + function / 10u);
    command[at++] = (char)('0' + function % 10u);
    command[at++] = (char)('0' + kind / 10u);
    command[at++] = (char)('0' + kind % 10u);
    command[at] = 0;
    startup.cb = sizeof(startup);
    if (CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &started)) {
        WaitForSingleObject(started.process, 0xFFFFFFFFu);
        GetExitCodeProcess(started.process, &code);
        CloseHandle(started.process);
        CloseHandle(started.thread);
    }
    return code;
}

void entry(void) {
    LPCSTR line = GetCommandLineA();
    DWORD len = length(line);
    DWORD function;
    DWORD kind;
    /* 引数の終わりが "warm:<関数の 2 桁><種類の 2 桁>" なら子。 */
    if (len > 10u && line[len - 5u] == ':' && line[len - 6u] == 'm' && line[len - 7u] == 'r') {
        child((DWORD)(line[len - 4u] - '0') * 10u + (DWORD)(line[len - 3u] - '0'), (DWORD)(line[len - 2u] - '0') * 10u + (DWORD)(line[len - 1u] - '0'));
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("pathwarm: start\r\n");
    GetModuleFileNameA(NULL, self, sizeof(self));
    for (function = 0; function < FUNCTIONS; function++) {
        put(NAMES[function]);
        for (kind = 0; kind < 2u * COUNT; kind++) {
            if (kind % 2u != 0 && kind / 2u >= WIDE_TEXTS) {
                continue;
            }
            put(kind % 2u != 0 ? " wide=" : " ");
            put_hex(spawn(function, kind));
        }
        put("\r\n");
    }
    put("pathwarm: end\r\n");
    ExitProcess(42);
}
