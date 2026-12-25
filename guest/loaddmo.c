/*
 * sake が関数を持たないシステムの DLL の後からの読み込み。体験版 b502b06fe9f1 (QLIE、Delphi の DirectShow の単位の初期化) と
 * 同じ綴りと順に Msdmo.dll・Ksuser.dll・Ksproxy.ax・olepro32.dll を LoadLibraryA で読み込み、同じ関数を GetProcAddress で引く
 * (体験版は返った番地を持つだけで呼ばない)。
 *
 * それぞれの DLL について書くもの: 読み込みの答えと最後のエラー、GetModuleFileNameA の書くパス、体験版の引く名前が在るか、
 * 無い名前の答えと最後のエラー、小文字の名前でもう一度読み込んだハンドルが同じか、GetModuleHandleA が同じか、
 * 拡張子の無い名前 (.dll を足すので、Ksproxy は無い)、三度の FreeLibrary と最後のエラー。olepro32.dll は体験版と同じく
 * SetErrorMode(0x8000) の間に読み込む。
 *
 * ハンドルと番地は実行のたびに変わるので、NULL かどうかと等しいかどうかを書く。各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD WINAPI GetModuleFileNameA(HANDLE module, char *buffer, DWORD size);
IMPORT DWORD WINAPI SetErrorMode(DWORD mode);

#define MARK 1234u

static const char *const msdmo[] = {
    "DMORegister", "DMOUnregister", "DMOEnum", "DMOGetTypes", "DMOGetName", "MoInitMediaType", "MoFreeMediaType",
    "MoCopyMediaType", "MoCreateMediaType", "MoDeleteMediaType", "MoDuplicateMediaType", NULL,
};
static const char *const ksuser[] = {"KsCreateAllocator", "KsCreateClock", "KsCreatePin", "KsCreateTopologyNode", NULL};
static const char *const ksproxy[] = {
    "KsGetMediaType", "KsGetMediaTypeCount", "KsGetMultiplePinFactoryItems", "KsOpenDefaultDevice", "KsResolveRequiredAttributes",
    "KsSynchronousDeviceControl", NULL,
};
static const char *const olepro32[] = {
    "OleCreatePropertyFrame", "OleCreateFontIndirect", "OleCreatePictureIndirect", "OleLoadPicture", NULL,
};

static char path[260];

static void answer(const char *dll, const char *what, DWORD value) {
    DWORD error = GetLastError();
    put(dll);
    put(what);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void one(const char *asked, const char *lower, const char *bare, const char *const *names) {
    HANDLE module;
    HANDLE again;
    DWORD i;
    SetLastError(MARK);
    module = LoadLibraryA(asked);
    answer(asked, ".load", module != NULL);
    SetLastError(MARK);
    answer(asked, ".path.length", GetModuleFileNameA(module, path, sizeof path));
    put(asked);
    put(".path=");
    put(path);
    put("\r\n");
    for (i = 0; names[i] != NULL; i++) {
        SetLastError(MARK);
        put("  ");
        answer(names[i], "", GetProcAddress(module, names[i]) != NULL);
    }
    SetLastError(MARK);
    answer(asked, ".proc.missing", GetProcAddress(module, "sake_no_such_function") != NULL);
    SetLastError(MARK);
    again = LoadLibraryA(lower);
    answer(asked, ".load.lower", again == module);
    SetLastError(MARK);
    answer(asked, ".handle", GetModuleHandleA(lower) == module);
    SetLastError(MARK);
    again = LoadLibraryA(bare);
    answer(asked, ".load.bare.same", again == module);
    SetLastError(MARK);
    answer(asked, ".free.first", (DWORD)FreeLibrary(module));
    SetLastError(MARK);
    answer(asked, ".free.second", (DWORD)FreeLibrary(module));
    if (again == module) {
        SetLastError(MARK);
        answer(asked, ".free.third", (DWORD)FreeLibrary(module));
    }
    SetLastError(MARK);
    module = LoadLibraryA(asked);
    answer(asked, ".load.again", module != NULL);
}

void entry(void) {
    DWORD mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loaddmo: start\r\n");
    one("Msdmo.dll", "msdmo.dll", "msdmo", msdmo);
    one("Ksuser.dll", "ksuser.dll", "KSUSER", ksuser);
    one("Ksproxy.ax", "ksproxy.ax", "ksproxy", ksproxy);
    mode = SetErrorMode(0x8000);
    one("olepro32.dll", "OLEPRO32.DLL", "olepro32", olepro32);
    SetErrorMode(mode);
    put("loaddmo: exit\r\n");
    ExitProcess(42);
}
