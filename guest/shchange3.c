/*
 * 変化の知らせ (SHChangeNotify) の関連付けの知らせは、プロセスのシェルがまだ名前を扱っていなければラストエラーに
 * ERROR_MOD_NOT_FOUND を残す。どの呼び出しの後から 0 になるかを、呼び出しごとの子プロセスで見る。
 *
 * 引数が "!" と一文字なら子で、その文字の呼び出しの後の関連付けの知らせのラストエラーを終了コードにする。
 */
#include "out.h"

typedef unsigned int UINT;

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

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, void *process_security, void *thread_security,
                                  BOOL inherit, DWORD flags, void *environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void WINAPI SHChangeNotify(LONG event, UINT flags, const void *first, const void *second);
IMPORT LONG WINAPI SHGetMalloc(void **out_malloc);
IMPORT unsigned short **WINAPI CommandLineToArgvW(const unsigned short *line, int *count);
IMPORT BOOL WINAPI IsUserAnAdmin(void);
IMPORT void WINAPI ILFree(void *list);
IMPORT UINT WINAPI DragQueryFileA(HANDLE drop, UINT index, char *name, UINT room);
IMPORT LONG WINAPI SHGetFolderPathA(HANDLE owner, int folder, HANDLE token, DWORD type, char *path);
IMPORT LONG WINAPI SHGetFolderPathW(HANDLE owner, int folder, HANDLE token, DWORD type, unsigned short *path);
IMPORT BOOL WINAPI SHGetSpecialFolderPathA(HANDLE owner, char *path, int folder, BOOL create);
IMPORT BOOL WINAPI SHGetSpecialFolderPathW(HANDLE owner, unsigned short *path, int folder, BOOL create);
IMPORT LONG WINAPI SHGetKnownFolderPath(const DWORD *id, DWORD flags, HANDLE token, unsigned short **path);
IMPORT LONG WINAPI SHGetFolderLocation(HANDLE owner, int folder, HANDLE token, DWORD reserved, void **list);
IMPORT LONG WINAPI SHGetSpecialFolderLocation(HANDLE owner, int folder, void **list);
IMPORT DWORD WINAPI SHGetFileInfoA(LPCSTR path, DWORD attributes, void *info, UINT size, UINT flags);
IMPORT DWORD WINAPI SHGetFileInfoW(const unsigned short *path, DWORD attributes, void *info, UINT size, UINT flags);
IMPORT LONG WINAPI SHPathPrepareForWriteA(HANDLE owner, void *site, LPCSTR path, DWORD flags);
IMPORT HANDLE WINAPI ExtractIconA(HANDLE instance, LPCSTR path, UINT index);
IMPORT LONG WINAPI SHCreateDirectoryExA(HANDLE owner, LPCSTR path, const void *security);

#define CASES 26u

static const char *const NAMES[CASES] = {
    "nothing",          "SHGetMalloc",     "CommandLineToArgvW",     "IsUserAnAdmin",
    "ILFree",           "DragQueryFileA",  "SHGetFolderPathA",       "SHGetFolderPathW",
    "folder-create",    "folder-default",  "SHGetSpecialFolderPathA", "SHGetSpecialFolderPathW",
    "SHGetKnownFolderPath", "SHGetFolderLocation", "SHGetSpecialFolderLocation", "SHGetFileInfoA",
    "SHGetFileInfoW",   "SHPathPrepareForWriteA", "ExtractIconA",    "notify-printer",
    "notify-type-4",    "notify-wide",     "notify-type-7",          "SHCreateDirectoryExA",
    "notify-narrow",    "icon-directory",
};

static const unsigned short WIDE[] = {'C', ':', '\\', 's', 'a', 'k', 'e', '-', 'n', 'o', 'n', 'e', 0};
static const unsigned short DIRECTORY[] = {'c', ':', '\\', 'd', 'i', 'r', 'e', 'c', 't', 'o', 'r', 'y', 0};
static const DWORD LOW[4] = {0xA520A1A4u, 0x4FF61780u, 0x731618BDu, 0x16AFC543u};

static char self[260];
static char command[300];
static char narrow[300];
static unsigned short wide[300];
static unsigned char info[0x2C0];

static void before(DWORD which) {
    void *list = NULL;
    unsigned short *path;
    int count;
    switch (which) {
    case 1: SHGetMalloc(&list); break;
    case 2: CommandLineToArgvW(WIDE, &count); break;
    case 3: IsUserAnAdmin(); break;
    case 4: ILFree(NULL); break;
    case 5: DragQueryFileA(NULL, 0, NULL, 0); break;
    case 6: SHGetFolderPathA(NULL, 5, NULL, 0, narrow); break;
    case 7: SHGetFolderPathW(NULL, 0x1A, NULL, 0, wide); break;
    case 8: SHGetFolderPathW(NULL, 0x8005, NULL, 0, wide); break;
    case 9: SHGetFolderPathW(NULL, 5, NULL, 1, wide); break;
    case 10: SHGetSpecialFolderPathA(NULL, narrow, 5, FALSE); break;
    case 11: SHGetSpecialFolderPathW(NULL, wide, 5, FALSE); break;
    case 12: SHGetKnownFolderPath(LOW, 0, NULL, &path); break;
    case 13: SHGetFolderLocation(NULL, 5, NULL, 0, &list); break;
    case 14: SHGetSpecialFolderLocation(NULL, 5, &list); break;
    case 15: SHGetFileInfoA("C:\\Windows", 0, info, 0x160, 0x1000); break;
    case 16: SHGetFileInfoW(DIRECTORY, 0x10, info, 0x2B4, 0x4010); break;
    case 17: SHPathPrepareForWriteA(NULL, NULL, "C:\\Windows", 0); break;
    case 18: ExtractIconA(GetModuleHandleA(NULL), "C:\\Windows\\system32\\imageres.dll", (UINT)-3); break;
    case 19: SHChangeNotify(0x2, 0x2, "C:\\sake-none", NULL); break;
    case 20: SHChangeNotify(0x2, 0x4, "C:\\sake-none", NULL); break;
    case 21: SHChangeNotify(0x2, 0x5, WIDE, NULL); break;
    case 22: SHChangeNotify(0x2, 0x7, WIDE, NULL); break;
    case 23: SHCreateDirectoryExA(NULL, "C:\\Windows", NULL); break;
    case 24: SHChangeNotify(0x2, 0x1, "C:\\sake-none", NULL); break;
    case 25: SHGetFileInfoA("c:\\directory", 0x10, info, 0x160, 0x1012); break;
    default: break;
    }
}

void entry(void) {
    LPCSTR line_text = GetCommandLineA();
    DWORD len = length(line_text);
    DWORD i;
    DWORD at = 0;
    if (len > 2u && line_text[len - 2u] == '!') {
        before((DWORD)(line_text[len - 1u] - 'A'));
        SetLastError(0x1234);
        SHChangeNotify(0x08000000, 0, NULL, NULL);
        ExitProcess(GetLastError());
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    len = GetModuleFileNameA(NULL, self, sizeof self);
    command[at++] = '"';
    for (i = 0; i < len; i++) {
        command[at++] = self[i];
    }
    command[at++] = '"';
    command[at++] = ' ';
    command[at++] = '!';
    for (i = 0; i < CASES; i++) {
        STARTUPINFOA startup = {0};
        PROCESS_INFORMATION child = {0};
        DWORD code = 0xFFFFFFFFu;
        command[at] = (char)('A' + i);
        startup.cb = sizeof startup;
        if (CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &child)) {
            WaitForSingleObject(child.process, 0xFFFFFFFFu);
            GetExitCodeProcess(child.process, &code);
            CloseHandle(child.process);
            CloseHandle(child.thread);
        }
        line(NAMES[i], code);
    }
    put("finished\r\n");
    ExitProcess(42);
}
