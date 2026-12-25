/*
 * 特別なフォルダーの問い合わせが、後の問い合わせの最後のエラーに残す印のゲスト (shell32 の SHGetFolderPathW・SHGetKnownFolderPath・
 * SHGetFileInfoA・SHPathPrepareForWriteA)。フォルダーの道筋はプロセスで初めて尋ねたときだけ最後のエラーが 0 で、覚えた後は
 * ERROR_NO_TOKEN になる。どの問い合わせがどれを覚えさせるかを、二つの問い合わせの全ての組を一組ずつ新しいプロセスで尋ねて表にする。
 *
 * 親は自分を引数付きの子として起こし、子は引数の二文字の問い合わせを順に行って、後の問い合わせの最後のエラーを終了コードで返す。
 * 行は先の問い合わせ、ビット i は i 番目の後の問い合わせが ERROR_NO_TOKEN だったこと。0 でも ERROR_NO_TOKEN でもない答えは
 * そのまま書く。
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
IMPORT LONG WINAPI SHGetKnownFolderPath(const DWORD *id, DWORD flags, HANDLE token, unsigned short **path);
IMPORT LONG WINAPI SHGetFolderPathW(HANDLE owner, int folder, HANDLE token, DWORD flags, unsigned short *path);
IMPORT DWORD WINAPI SHGetFileInfoA(LPCSTR path, DWORD attributes, void *info, UINT size, UINT flags);
IMPORT LONG WINAPI SHPathPrepareForWriteA(HANDLE owner, void *site, LPCSTR path, DWORD flags);

#define MARK 1234u
#define ERROR_NO_TOKEN 1008u
#define FOLDERS 23u
#define KINDS 26u

/* 問い合わせの番号 0 から 22 の CSIDL。23 は LocalLow、24 はフォルダーのアイコンの場所、25 は書く前の用意。 */
static const unsigned char folders[FOLDERS] = {
    0x05, 0x1A, 0x1C, 0x28, 0x23, 0x24, 0x25, 0x29, 0x02, 0x0B, 0x10, 0x14,
    0x16, 0x17, 0x18, 0x19, 0x26, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x11,
};

static char self[260];
static char command[300];
static unsigned short wide[300];
static unsigned char info[0x160];

static DWORD ask(DWORD kind) {
    static const DWORD low[4] = {0xA520A1A4u, 0x4FF61780u, 0x731618BDu, 0x16AFC543u};
    unsigned short *path;
    SetLastError(MARK);
    if (kind < FOLDERS) {
        SHGetFolderPathW(NULL, folders[kind], NULL, 0, wide);
    } else if (kind == FOLDERS) {
        SHGetKnownFolderPath(low, 0, NULL, &path);
    } else if (kind == FOLDERS + 1u) {
        SHGetFileInfoA("c:\\directory", 0x10, info, sizeof(info), 0x1010);
    } else if (kind == FOLDERS + 2u) {
        SHPathPrepareForWriteA(NULL, NULL, "C:\\", 0);
    }
    return GetLastError();
}

/* 先の問い合わせ `before` と後の `after` の子の、後の問い合わせの最後のエラー。 */
static DWORD pair(DWORD tail, DWORD before, DWORD after) {
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION child = {0};
    DWORD code = 0;
    command[tail] = (char)('A' + before);
    command[tail + 1u] = (char)('A' + after);
    startup.cb = sizeof(startup);
    if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &child)) {
        return 0xFFFFFFFFu;
    }
    WaitForSingleObject(child.process, 0xFFFFFFFFu);
    GetExitCodeProcess(child.process, &code);
    CloseHandle(child.process);
    CloseHandle(child.thread);
    return code;
}

void entry(void) {
    LPCSTR line = GetCommandLineA();
    DWORD len = length(line);
    DWORD at = 0;
    DWORD before;
    DWORD after;
    DWORD i;
    /* 引数の始めが "!" なら子。 */
    if (len > 3u && line[len - 3u] == '!') {
        ask((DWORD)(line[len - 2u] - 'A'));
        ExitProcess(ask((DWORD)(line[len - 1u] - 'A')));
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncepairs: start\r\n");
    len = GetModuleFileNameA(NULL, self, sizeof(self));
    command[at++] = '"';
    for (i = 0; i < len; i++) {
        command[at++] = self[i];
    }
    command[at++] = '"';
    command[at++] = ' ';
    command[at++] = '!';
    /* 最後の行は、先の問い合わせの無い (知らない番号の) もの。 */
    for (before = 0; before <= KINDS; before++) {
        DWORD kept = 0;
        for (after = 0; after < KINDS; after++) {
            DWORD error = pair(at, before, after);
            if (error == ERROR_NO_TOKEN) {
                kept |= 1u << after;
            } else if (error != 0) {
                put(" other ");
                put_hex(after);
                put("=");
                put_hex(error);
                put("\r\n");
            }
        }
        put("after ");
        put_hex(before < FOLDERS ? folders[before] : before + 0x100u);
        put("=");
        put_hex(kept);
        put("\r\n");
    }
    put("oncepairs: end\r\n");
    ExitProcess(42);
}
