/*
 * 作る指定と既定の道筋の問い合わせ、アイコンの在る所の問い合わせが、後の特別なフォルダーの問い合わせの最後のエラーに残す印のゲスト
 * (shell32 の SHGetFolderPathW・SHGetKnownFolderPath・SHGetFileInfoA・SHPathPrepareForWriteA・ExtractIconA)。やり方と表の読み方は
 * guest/oncepairs.c と同じ。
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
IMPORT HANDLE WINAPI ExtractIconA(HANDLE instance, LPCSTR file, UINT index);
IMPORT LONG WINAPI SHPathPrepareForWriteA(HANDLE owner, void *site, LPCSTR path, DWORD flags);

#define MARK 1234u
#define ERROR_NO_TOKEN 1008u
#define FOLDERS 22u
#define KINDS 23u
#define BEFORES 57u

/* 後の問い合わせの番号 0 から 21 の CSIDL。22 は LocalLow。 */
static const unsigned char folders[FOLDERS] = {
    0x05, 0x1A, 0x1C, 0x28, 0x23, 0x24, 0x25, 0x29, 0x02, 0x0B, 0x10, 0x14,
    0x16, 0x17, 0x18, 0x19, 0x26, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E,
};

/* 先の問い合わせの番号 46 からの、SHGetFileInfoA の名前・属性・旗。 */
static const struct {
    LPCSTR name;
    DWORD attributes;
    UINT flags;
} icons[7] = {
    {"c:\\directory", 0x10, 0x1012},
    {"c:\\directory", 0x10, 0x1011},
    {"", 0x10, 0x1010},
    {"c:\\sake no such directory", 0x10, 0x1000},
    {"C:\\Windows", 0, 0x1000},
    {"C:\\Windows\\System32", 0, 0x1000},
    {"C:\\Program Files (x86)", 0, 0x1000},
};

static char self[260];
static char command[600];
static unsigned short wide[300];
static unsigned char info[0x160];

static const DWORD low[4] = {0xA520A1A4u, 0x4FF61780u, 0x731618BDu, 0x16AFC543u};

static DWORD ask(DWORD kind) {
    unsigned short *path;
    SetLastError(MARK);
    if (kind < FOLDERS) {
        SHGetFolderPathW(NULL, folders[kind], NULL, 0, wide);
    } else {
        SHGetKnownFolderPath(low, 0, NULL, &path);
    }
    return GetLastError();
}

/* 引数に書いてある利用者のスタート メニューの道筋に `tail` を足した名前のアイコンの在る所を尋ねる。 */
static void menu(LPCSTR tail) {
    static char name[300];
    LPCSTR line = GetCommandLineA();
    DWORD end = length(line) - 4u;
    DWORD from = 1;
    DWORD at = 0;
    while (line[from] != '"') {
        from++;
    }
    for (from += 2u; from < end; from++) {
        name[at++] = line[from];
    }
    while (*tail != 0) {
        name[at++] = *tail++;
    }
    SHGetFileInfoA(name, 0, info, sizeof(info), 0x1000);
}

/* 先の問い合わせ: 0 から 21 は作る指定、22 は LocalLow の作る指定、23 から 44 は既定の道筋、45 は Windows の道筋の種類 2、46 から 52 はアイコンの
 * 在る所、53 は無い道筋の書く前の用意、54 はフォルダーのアイコン、55 と 56 は利用者のスタート メニューとそのプログラムのアイコンの在る所。 */
static void prepare(DWORD kind) {
    unsigned short *path;
    if (kind < FOLDERS) {
        SHGetFolderPathW(NULL, 0x8000 | folders[kind], NULL, 0, wide);
    } else if (kind == 22u) {
        SHGetKnownFolderPath(low, 0x8000, NULL, &path);
    } else if (kind < 45u) {
        SHGetFolderPathW(NULL, folders[kind - 23u], NULL, 1, wide);
    } else if (kind == 45u) {
        SHGetFolderPathW(NULL, 0x24, NULL, 2, wide);
    } else if (kind < 53u) {
        SHGetFileInfoA(icons[kind - 46u].name, icons[kind - 46u].attributes, info, sizeof(info), icons[kind - 46u].flags);
    } else if (kind == 53u) {
        SHPathPrepareForWriteA(NULL, NULL, "C:\\sake no such directory\\x", 0);
    } else if (kind == 55u) {
        menu("");
    } else if (kind == 56u) {
        menu("\\Programs");
    } else {
        ExtractIconA(GetModuleHandleA(NULL), "C:\\Windows\\system32\\imageres.dll", (UINT)-3);
    }
}

/* 先の問い合わせ `before` と後の `after` の子の、後の問い合わせの最後のエラー。 */
static DWORD pair(DWORD tail, DWORD before, DWORD after) {
    STARTUPINFOA startup = {0};
    PROCESS_INFORMATION child = {0};
    DWORD code = 0;
    command[tail] = (char)('0' + before);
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
        prepare((DWORD)(line[len - 2u] - '0'));
        ExitProcess(ask((DWORD)(line[len - 1u] - 'A')));
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("oncemarks: start\r\n");
    len = GetModuleFileNameA(NULL, self, sizeof(self));
    command[at++] = '"';
    for (i = 0; i < len; i++) {
        command[at++] = self[i];
    }
    command[at++] = '"';
    command[at++] = ' ';
    SHGetFolderPathW(NULL, 0x0B, NULL, 0, wide);
    for (i = 0; wide[i] != 0; i++) {
        command[at++] = (char)wide[i];
    }
    command[at++] = ' ';
    command[at++] = '!';
    for (before = 0; before < BEFORES; before++) {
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
        put_hex(before);
        put("=");
        put_hex(kept);
        put("\r\n");
    }
    put("oncemarks: end\r\n");
    ExitProcess(42);
}
