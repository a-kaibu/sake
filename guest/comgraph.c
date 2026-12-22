/*
 * CoCreateInstance で DirectShow の FilterGraph を作る縦の測定 (体験版 0b71、椎名里緒): 作ってすぐ Release し、DirectShow が
 * 使えるかどうかを見る。COM を初期化していないスレッド、IID (IGraphBuilder・IFilterGraph・IMediaControl・IUnknown・無いもの)、
 * CLSCTX、参照の数、IID どうしのポインタの同じか、最後のエラーを書く。各 CoCreateInstance の前に最後のエラーを 1234、
 * 出力先を 0xCCCCCCCC にする。
 *
 * 成功した CoCreateInstance の最後のエラーは、サーバを初めて載せるときの DLL の探し方の名残で、実行のたびに 0 か 0x36b7 に
 * なる。なので、変わったかどうかだけを書く。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

#define MARK 1234u
#define FILL ((void *)0xCCCCCCCCu)

static const GUID CLSID_GRAPH = {0xe436ebb3, 0x524f, 0x11ce, {0x9f, 0x53, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_BUILDER = {0x56a868a9, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID IID_GRAPH = {0x56a8689f, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID IID_CONTROL = {0x56a868b1, 0x0ad4, 0x11ce, {0xb0, 0x3a, 0x00, 0x20, 0xaf, 0x0b, 0xa7, 0x70}};
static const GUID IID_DS = {0x279afa83, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);

typedef HRESULT(WINAPI *QIFN)(void *self, const GUID *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);

static void make(const char *name, DWORD context, const GUID *iid) {
    void *object = FILL;
    HRESULT hr;
    DWORD error;
    SetLastError(MARK);
    hr = CoCreateInstance(&CLSID_GRAPH, NULL, context, iid, &object);
    error = GetLastError();
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" out=");
    put_hex(object == NULL ? 0u : (object == FILL ? 2u : 1u));
    if (hr == 0) {
        put(" changed=");
        put_hex(error != MARK);
    } else {
        put(" error=");
        put_hex(error);
    }
    put("\r\n");
    if (hr == 0) {
        void *same = NULL;
        line("  addref", ((REFFN)(*(void ***)object)[1])(object));
        line("  release", ((REFFN)(*(void ***)object)[2])(object));
        SetLastError(MARK);
        line("  query", (DWORD)((QIFN)(*(void ***)object)[0])(object, iid, &same));
        line("  query.error", GetLastError());
        line("  query.same", same == object);
        line("  query.release", ((REFFN)(*(void ***)same)[2])(same));
        SetLastError(MARK);
        line("  last", ((REFFN)(*(void ***)object)[2])(object));
        line("  last.error", GetLastError());
    }
}

/* object から iid を照会し、答えと、object と同じポインタかを書く。 */
static void cross(const char *name, void *object, const GUID *iid) {
    void *got = FILL;
    HRESULT hr;
    SetLastError(MARK);
    hr = ((QIFN)(*(void ***)object)[0])(object, iid, &got);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" same=");
    put_hex(got == object);
    put(" out=");
    put_hex(got == NULL ? 0u : (got == FILL ? 2u : 1u));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    if (hr == 0) {
        line("  addref.object", ((REFFN)(*(void ***)object)[1])(object));
        line("  release.got", ((REFFN)(*(void ***)got)[2])(got));
        line("  release.object", ((REFFN)(*(void ***)object)[2])(object));
    }
}

void entry(void) {
    void *object = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    make("uninitialized", 1, &IID_BUILDER);
    line("initialize", (DWORD)CoInitialize(NULL));
    make("builder", 1, &IID_BUILDER);
    make("builder.again", 1, &IID_BUILDER);
    make("graph", 1, &IID_GRAPH);
    make("control", 1, &IID_CONTROL);
    make("unknown", 1, &IID_UNKNOWN);
    make("other", 1, &IID_DS);
    make("local_server", 4, &IID_BUILDER);
    make("any", 23, &IID_BUILDER);
    if (CoCreateInstance(&CLSID_GRAPH, NULL, 1, &IID_BUILDER, &object) == 0) {
        cross("cross.graph", object, &IID_GRAPH);
        cross("cross.control", object, &IID_CONTROL);
        cross("cross.unknown", object, &IID_UNKNOWN);
        cross("cross.other", object, &IID_DS);
        line("cross.last", ((REFFN)(*(void ***)object)[2])(object));
    }
    CoUninitialize();
    ExitProcess(42);
}
