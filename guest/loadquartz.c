/*
 * quartz.dll の読み込みと解放の縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary)。sake の quartz.dll はゲストの中で動く DLL なので、
 * 表の DLL と同じに、頼んだときだけ読み込まれ、全て放すと一緒に読み込まれた DLL (ws2_32 など) ごと外れることを確かめる。
 *
 * 二度読み込んで二度放し、もう一度読み込んで放す。その後 CoCreateInstance でフィルタグラフを作り、COM の読み込んだ quartz.dll は、
 * 自分の読み込んだ分を放しても残ることと、そのパスを確かめる。各呼び出しの前に最後のエラーを 1234 にし、答え・最後のエラー・GetModuleFileNameA の
 * 書くパスと、その度に quartz.dll・winmm.dll・ws2_32.dll・dsound.dll がハンドルを持つかを書く。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HRESULT WINAPI CoInitialize(void *reserved);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u

static const GUID CLSID_FILTER_GRAPH = {0xe436ebb3, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};

static void present(const char *label) {
    static const char *const names[] = {"quartz.dll", "winmm.dll", "ws2_32.dll", "dsound.dll"};
    DWORD i;
    put(label);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        HANDLE got;
        SetLastError(MARK);
        got = GetModuleHandleA(names[i]);
        put(" ");
        put_hex((DWORD)(got != NULL));
        put(":");
        put_hex(GetLastError());
    }
    put("\r\n");
}

static HANDLE load(const char *label) {
    char path[300];
    HANDLE got;
    DWORD error, len;
    SetLastError(MARK);
    got = LoadLibraryA("quartz.dll");
    error = GetLastError();
    put(label);
    put(" null=");
    put_hex((DWORD)(got == NULL));
    put(" error=");
    put_hex(error);
    len = got == NULL ? 0 : GetModuleFileNameA(got, path, sizeof path);
    if (len != 0 && len < sizeof path) {
        path[len] = 0;
        put(" path=");
        put(path);
    }
    put("\r\n");
    return got;
}

static void drop(HANDLE module) {
    BOOL done;
    SetLastError(MARK);
    done = FreeLibrary(module);
    put("free=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    HANDLE got, again;
    void *graph = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    present("start");
    got = load("first");
    present("loaded");
    again = load("second");
    put("same=");
    put_hex((DWORD)(got == again));
    put("\r\n");
    drop(got);
    present("one_left");
    drop(got);
    present("freed");
    got = load("third");
    present("reloaded");
    drop(got);
    present("end");
    CoInitialize(NULL);
    put("graph=");
    put_hex((DWORD)CoCreateInstance(&CLSID_FILTER_GRAPH, NULL, 1, &IID_UNKNOWN, &graph));
    put("\r\n");
    got = load("held");
    present("held");
    drop(got);
    present("kept");
    ExitProcess(42);
}
