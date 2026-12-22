/*
 * 体験版 c02c の Inno Setup の子 trial.tmp と同じ DLL (advapi32・comctl32・comdlg32・gdi32・kernel32・mpr・ole32・oleaut32・shell32・user32・
 * version) を import し、uxtheme.dll を読み込んだプロセスで、riched20.dll と riched32.dll を体験版と同じ順に読み込み、どの DLL が
 * 読み込まれているかをその度に書くゲスト (書き方は guest/richctl.c)。体験版と同じ manifest (guest/richwiz.rc) を持つ。
 * import する関数は InitCommonControls の他は呼ばず、番地を volatile の変数に書いて import を残す。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT LONG WINAPI RegCloseKey(HANDLE key);
IMPORT DWORD WINAPI CommDlgExtendedError(void);
IMPORT HANDLE WINAPI GetStockObject(int object);
IMPORT BOOL WINAPI SHGetSpecialFolderPathA(HANDLE owner, char *path, int folder, BOOL create);
IMPORT int WINAPI GetSystemMetrics(int index);
IMPORT void WINAPI CoUninitialize(void);
IMPORT void WINAPI InitCommonControls(void);
IMPORT DWORD WINAPI GetFileVersionInfoSizeA(LPCSTR name, DWORD *handle);
IMPORT DWORD WINAPI WNetGetUniversalNameA(LPCSTR path, DWORD level, void *buffer, DWORD *size);
IMPORT LONG WINAPI OleLoadPicture(void *stream, LONG size, BOOL keep_original, const void *iid, void **picture);

#define MARK 1234u

/* import を残すための番地 (書くだけで呼ばない。比べると C の翻訳器が真に畳んで import を消す)。 */
static void *volatile keep[9];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void known(const char *when) {
    static const char *const names[] = {
        "advapi32.dll", "clbcatq.dll", "combase.dll", "comdlg32.dll", "coml2.dll", "difxapi.dll", "gdi32.dll", "gdi32full.dll",
        "gdiplus.dll", "imagehlp.dll", "imm32.dll", "kernel32.dll", "kernelbase.dll", "msctf.dll", "msvcp_win.dll",
        "normaliz.dll", "nsi.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll", "psapi.dll", "rpcrt4.dll", "sechost.dll",
        "setupapi.dll", "shcore.dll", "shell32.dll", "shlwapi.dll", "ucrtbase.dll", "user32.dll", "win32u.dll", "wldap32.dll",
        "ws2_32.dll", "wow64.dll", "usp10.dll", "msls31.dll", "comctl32.dll", "uxtheme.dll", "riched20.dll", "riched32.dll",
        "msftedit.dll", "mpr.dll", "version.dll",
    };
    DWORD i;
    put(when);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        put(" ");
        put(names[i]);
        put("=");
        put_hex((DWORD)(GetModuleHandleA(names[i]) != NULL));
    }
    put("\r\n");
}

static HANDLE load(const char *name) {
    HANDLE loaded;
    SetLastError(MARK);
    loaded = LoadLibraryA(name);
    put("load.");
    put(name);
    put_value("", (DWORD)(loaded != NULL));
    put_value(" error", GetLastError());
    put("\r\n");
    return loaded;
}

void entry(void) {
    HANDLE rich20;
    HANDLE rich32;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("richwiz: start\r\n");
    keep[0] = (void *)&RegCloseKey;
    keep[1] = (void *)&CommDlgExtendedError;
    keep[2] = (void *)&GetStockObject;
    keep[3] = (void *)&SHGetSpecialFolderPathA;
    keep[4] = (void *)&GetSystemMetrics;
    keep[5] = (void *)&CoUninitialize;
    keep[6] = (void *)&GetFileVersionInfoSizeA;
    keep[7] = (void *)&WNetGetUniversalNameA;
    keep[8] = (void *)&OleLoadPicture;
    InitCommonControls();
    known("start");
    load("uxtheme.dll");
    known("uxtheme");
    rich20 = load("RICHED20.DLL");
    known("riched20");
    rich32 = load("RICHED32.DLL");
    known("riched32");
    put_value("same", (DWORD)(rich20 == rich32));
    put_value(" again", (DWORD)(LoadLibraryA("RICHED20.DLL") == rich20));
    put("\r\n");
    put("richwiz: end\r\n");
    ExitProcess(42);
}
