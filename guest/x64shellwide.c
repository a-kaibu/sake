/*
 * x64 から呼ぶ shell32 の関数のうち、ポインタの幅で変わる引数と答えを持つもの (SHGetSpecialFolderPathA・
 * SHGetKnownFolderPath と CoTaskMemFree・SHGetPathFromIDListA と ILFree・DragAcceptFiles・ExtractIconA・
 * SHPathPrepareForWriteA)。フォルダーの道筋は機械ごとに違うので、比べた結果だけを書く。
 */
#include "out.h"

typedef unsigned short WCHAR;
typedef unsigned int UINT;
typedef struct {
    DWORD data1;
    unsigned short data2, data3;
    unsigned char data4[8];
} GUID;

IMPORT BOOL WINAPI SHGetSpecialFolderPathA(HANDLE owner, char *path, int folder, BOOL create);
IMPORT LONG WINAPI SHGetKnownFolderPath(const GUID *id, DWORD flags, HANDLE token, WCHAR **path);
IMPORT void WINAPI CoTaskMemFree(void *block);
IMPORT LONG WINAPI SHGetSpecialFolderLocation(HANDLE owner, int folder, void **list);
IMPORT BOOL WINAPI SHGetPathFromIDListA(const void *list, char *path);
IMPORT void WINAPI ILFree(void *list);
IMPORT void WINAPI DragAcceptFiles(HANDLE window, BOOL accept);
IMPORT HANDLE WINAPI ExtractIconA(HANDLE instance, LPCSTR file, UINT index);
IMPORT LONG WINAPI SHPathPrepareForWriteA(HANDLE owner, void *site, LPCSTR path, DWORD flags);
IMPORT HANDLE WINAPI CreateWindowExA(DWORD ex, LPCSTR class_name, LPCSTR title, DWORD style, int x, int y, int width, int height, HANDLE parent, HANDLE menu, HANDLE instance, LPVOID param);
IMPORT LONG WINAPI GetWindowLongA(HANDLE window, int index);
IMPORT BOOL WINAPI DestroyWindow(HANDLE window);

typedef long long (*PROCEDURE)(HANDLE window, UINT message, unsigned long long w, long long l);
typedef struct {
    UINT style;
    PROCEDURE procedure;
    int class_extra, window_extra;
    HANDLE instance, icon, cursor, background;
    LPCSTR menu, name;
} WNDCLASSA;
IMPORT unsigned short WINAPI RegisterClassA(const WNDCLASSA *cls);
IMPORT long long WINAPI DefWindowProcA(HANDLE window, UINT message, unsigned long long w, long long l);

#define APPDATA 0x1a
#define ROAMING                                                                                                        \
    {                                                                                                                  \
        0x3eb685dbu, 0x65f9, 0x4cf6, {                                                                                 \
            0xa0, 0x3a, 0xe3, 0xef, 0x65, 0x72, 0x9f, 0x3d                                                             \
        }                                                                                                              \
    }
#define WS_EX_ACCEPTFILES 0x10u
#define GWL_EXSTYLE (-20)

static long long procedure(HANDLE window, UINT message, unsigned long long w, long long l) {
    return DefWindowProcA(window, message, w, l);
}

static void folders(void) {
    static char direct[260], listed[260];
    static const GUID roaming = ROAMING;
    WCHAR *known = NULL;
    void *list = NULL;
    BOOL got;
    DWORD i;
    got = SHGetSpecialFolderPathA(NULL, direct, APPDATA, FALSE);
    line("special", (DWORD)got);
    line("special.drive", (DWORD)(direct[1] == ':'));
    line("location", (DWORD)SHGetSpecialFolderLocation(NULL, APPDATA, &list));
    got = SHGetPathFromIDListA(list, listed);
    line("listed", (DWORD)got);
    for (i = 0; direct[i] != 0 && direct[i] == listed[i]; i++) {
    }
    line("listed.same", (DWORD)(direct[i] == listed[i]));
    ILFree(list);
    line("known", (DWORD)SHGetKnownFolderPath(&roaming, 0, NULL, &known));
    for (i = 0; known != NULL && direct[i] != 0 && (unsigned char)direct[i] == known[i]; i++) {
    }
    line("known.same", (DWORD)(known != NULL && direct[i] == 0 && known[i] == 0));
    CoTaskMemFree(known);
}

void entry(void) {
    static WNDCLASSA cls;
    HANDLE window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64shellwide: start\r\n");
    folders();
    cls.procedure = procedure;
    cls.name = "x64shellwide";
    line("class", (DWORD)(RegisterClassA(&cls) != 0));
    window = CreateWindowExA(0, "x64shellwide", "shell", 0, 0, 0, 10, 10, NULL, NULL, NULL, NULL);
    line("window", (DWORD)(window != NULL));
    DragAcceptFiles(window, TRUE);
    line("accept", (DWORD)GetWindowLongA(window, GWL_EXSTYLE) & WS_EX_ACCEPTFILES);
    DragAcceptFiles(window, FALSE);
    line("refuse", (DWORD)GetWindowLongA(window, GWL_EXSTYLE) & WS_EX_ACCEPTFILES);
    DestroyWindow(window);
    line("icon.missing", (DWORD)(ExtractIconA(NULL, "C:\\no-such-directory\\none.exe", 0) != NULL));
    line("icon.error", GetLastError());
    line("prepare", (DWORD)SHPathPrepareForWriteA(NULL, NULL, "C:\\Windows\\none.txt", 0));
    put("x64shellwide: end\r\n");
    ExitProcess(42);
}
