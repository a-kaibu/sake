/*
 * 体験版 206195984562 (WinRAR の自己解凍書庫) と同じ DLL (advapi32・kernel32・comctl32・comdlg32・gdi32・shell32・user32・ole32) を
 * import したプロセスで riched32.dll を読み込んだ後に、どの DLL が読み込まれているかを書くゲスト。体験版は riched32.dll を読み込んだ後で
 * GetModuleHandleA("shlwapi.dll") を問う。KnownDLLs と usp10・msls31・comctl32・uxtheme・riched20・msftedit の有無を、読み込みの答えと
 * 最後のエラーと共に書く (msvcrt は sake では C のランタイムのゲストの DLL で後から読み込めないので問わない)。Windows 実機 (808) では、
 * 体験版と同じコモンコントロール版 6 の manifest を付けても同じ出力だった (manifest つきは要求する特権の無い manifest として
 * 昇格を求められるので、ここでは付けない)。import する関数は呼ばず、番地を volatile の変数に書いて import を残す。
 */
#include "out.h"

typedef struct {
    DWORD size;
    DWORD classes;
} InitEx;

IMPORT BOOL WINAPI InitCommonControlsEx(const InitEx *init);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT DWORD WINAPI CommDlgExtendedError(void);
IMPORT HANDLE WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI SHGetSpecialFolderPathA(HANDLE owner, char *path, int folder, BOOL create);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT void WINAPI CoUninitialize(void);

#define MARK 1234u

/* import を残すための番地 (書くだけで呼ばない。比べると C の翻訳器が真に畳んで import を消す)。 */
static void *volatile keep[6];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

void entry(void) {
    static const char *const names[] = {
        "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
        "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll",
        "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
        "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
        "ws2_32.dll", "wow64.dll", "usp10.dll", "msls31.dll", "comctl32.dll", "uxtheme.dll", "riched20.dll", "msftedit.dll",
    };
    InitEx init;
    HANDLE riched;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("richctl: start\r\n");
    keep[0] = (void *)&RegCloseKey;
    keep[1] = (void *)&CommDlgExtendedError;
    keep[2] = (void *)&GetStockObject;
    keep[3] = (void *)&SHGetSpecialFolderPathA;
    keep[4] = (void *)&GetSystemMetrics;
    keep[5] = (void *)&CoUninitialize;
    init.size = sizeof init;
    init.classes = 0xff;
    put_value("init", (DWORD)InitCommonControlsEx(&init));
    put("\r\n");
    SetLastError(MARK);
    riched = LoadLibraryA("riched32.dll");
    put_value("load.riched32", (DWORD)(riched != NULL));
    put_value(" error", GetLastError());
    put("\r\n");
    put("known");
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        put(" ");
        put(names[i]);
        put("=");
        put_hex((DWORD)(GetModuleHandleA(names[i]) != NULL));
    }
    put("\r\n");
    put("richctl: end\r\n");
    ExitProcess(42);
}
