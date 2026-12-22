/*
 * CoCreateInstance で WebBrowser の部品 (Shell.Explorer) を作る答えと最後のエラー、GlobalAlloc の固定のブロックの上の流れ
 * (CreateStreamOnHGlobal) の答えと最後のエラー。体験版 206195984562 は CLSCTX 5 で部品を作り、GlobalAlloc(0x40) の固定の
 * ブロックを流れにする。
 *
 * 各呼び出しの前に最後のエラーを 1234、出力先を 0xCCCCCCCC にし、答え・最後のエラー・出力先が 0 か・触れなかったかを書く。
 * 番地は書かない。解放した後のブロックは触らない。部品を作れたときの最後のエラーは、DLL を読み込む途中の名残で同じ機械でも実行の
 * たびに変わる (0x36b7・0x583・2) ので書かない。
 */
#include "out.h"
#include "user.h"

typedef long HRESULT;
typedef struct {
    DWORD words[4];
} GUID;
typedef void **COM;

IMPORT HRESULT WINAPI OleInitialize(LPVOID reserved);
IMPORT void WINAPI OleUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, COM *made);
IMPORT HRESULT WINAPI CreateStreamOnHGlobal(HANDLE memory, BOOL release, COM *stream);
IMPORT HANDLE WINAPI GlobalAlloc(UINT flags, SIZE_T size);
IMPORT SIZE_T WINAPI GlobalSize(HANDLE memory);

#define MARK 1234u
#define FILL ((COM)0xCCCCCCCCu)
#define GMEM_ZEROINIT 0x40u
#define GMEM_MOVEABLE 2u

static const GUID CLSID_WEB_BROWSER = {{0x8856F961, 0x11D0340A, 0xC0006BA9, 0xA205D74F}};
static const GUID IID_UNKNOWN = {{0x00000000, 0x00000000, 0x000000C0, 0x46000000}};
static const GUID IID_OLE_OBJECT = {{0x00000112, 0x00000000, 0x000000C0, 0x46000000}};

typedef DWORD(WINAPI *RELEASE)(COM self);

static void answer(const char *name, HRESULT hr, COM made, BOOL steady) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    if (steady) {
        put(" error=");
        put_hex(error);
    }
    put(" null=");
    put_hex(made == NULL);
    put(" kept=");
    put_hex(made == FILL);
    put("\r\n");
}

static void release(const char *name, COM made) {
    DWORD left;
    SetLastError(MARK);
    left = ((RELEASE)(*(void ***)made)[2])(made);
    put(name);
    put(" release=");
    put_hex(left);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void make(const char *name, DWORD context, const GUID *iid, void *outer) {
    COM made = FILL;
    HRESULT hr;
    SetLastError(MARK);
    hr = CoCreateInstance(&CLSID_WEB_BROWSER, outer, context, iid, &made);
    answer(name, hr, made, hr != 0);
    if (hr == 0) {
        release(name, made);
    }
}

static void stream(const char *name, UINT flags, SIZE_T size) {
    COM made = FILL;
    HRESULT hr;
    HANDLE memory = GlobalAlloc(flags, size);
    SetLastError(MARK);
    hr = CreateStreamOnHGlobal(memory, TRUE, &made);
    answer(name, hr, made, TRUE);
    line("  size", GlobalSize(memory));
    if (hr == 0) {
        release(name, made);
    }
}

void WINAPI entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("webmake: start\r\n");
    make("uninitialized.5", 5, &IID_UNKNOWN, NULL);
    line("ole", (DWORD)OleInitialize(NULL));
    make("first.5", 5, &IID_UNKNOWN, NULL);
    make("second.5", 5, &IID_UNKNOWN, NULL);
    make("inproc.1", 1, &IID_UNKNOWN, NULL);
    make("all.17", 0x17, &IID_UNKNOWN, NULL);
    make("ole.object.5", 5, &IID_OLE_OBJECT, NULL);
    make("none.0", 0, &IID_UNKNOWN, NULL);
    make("handler.2", 2, &IID_UNKNOWN, NULL);
    make("local.4", 4, &IID_UNKNOWN, NULL);
    stream("fixed.zero", GMEM_ZEROINIT, 101);
    stream("fixed", 0, 64);
    stream("fixed.odd", GMEM_ZEROINIT, 1);
    stream("moveable", GMEM_MOVEABLE, 101);
    SetLastError(MARK);
    OleUninitialize();
    line("uninitialize.error", GetLastError());
    put("webmake: end\r\n");
    ExitProcess(42);
}
