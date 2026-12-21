/*
 * CoCreateInstance で DirectSound の装置を作る縦の測定 (体験版 7766 の Liar-soft の作り方): COM を初期化していない
 * スレッド、CLSID_DirectSound と CLSID_DirectSound8 の作成の行列 (IID・集約・CLSCTX)、
 * Initialize の前の装置の方法の答え、Initialize(NULL) の後の方法の答え、参照の数、CoUninitialize の後。
 *
 * 各 CoCreateInstance の前に最後のエラーを 1234、出力先を 0xCCCCCCCC にし、答え・出力先が 0 か・出力先に触れたか・
 * 最後のエラーを書く。実行のたびに変わる値 (番地) は書かない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

#define MARK 1234u
#define FILL ((void *)0xCCCCCCCCu)

static const GUID CLSID_DS = {0x47d4d946, 0x62e8, 0x11cf, {0x93, 0xbc, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID CLSID_DS8 = {0x3901cc3f, 0x84b5, 0x4fa4, {0xba, 0x35, 0xaa, 0x81, 0x72, 0xb8, 0xa0, 0x9b}};
static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_DS = {0x279afa83, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_DS8 = {0xc50a7e93, 0xf395, 0x4834, {0x9e, 0xf6, 0x7f, 0xa9, 0x9d, 0xe5, 0x09, 0x66}};
static const GUID IID_DSB = {0x279afa85, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};

IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);
IMPORT HRESULT WINAPI DirectSoundCreate(const GUID *device, void **object, void *outer);
IMPORT void *WINAPI CoTaskMemAlloc(DWORD size);
IMPORT void WINAPI CoTaskMemFree(void *block);

typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *CSB)(void *self, void *desc, void **out, void *outer);
typedef HRESULT(WINAPI *ONEFN)(void *self, void *arg);
typedef HRESULT(WINAPI *DUPFN)(void *self, void *buffer, void **out);
typedef HRESULT(WINAPI *COOP)(void *self, HWND hwnd, DWORD level);
typedef HRESULT(WINAPI *SETFN)(void *self, DWORD value);
typedef HRESULT(WINAPI *NOARG)(void *self);

static void **table(void *object) {
    return *(void ***)object;
}

static DWORD release(void *object) {
    return ((REFFN)table(object)[2])(object);
}

/* 作って一行書き、作れたものを返す。最後のエラーを書かないのは、実行のたびに 0 と 0x36b7 のどちらにもなる回だけ。 */
static void *create_silent(const char *name, const GUID *clsid, const GUID *iid) {
    void *object = FILL;
    HRESULT hr = CoCreateInstance(clsid, NULL, 1, iid, &object);
    line(name, (DWORD)hr);
    return hr == 0 ? object : NULL;
}

/* 作って一行書き、作れたものを返す。 */
static void *create(const char *name, const GUID *clsid, void *outer, DWORD context, const GUID *iid) {
    void *object = FILL;
    HRESULT hr;
    SetLastError(MARK);
    hr = CoCreateInstance(clsid, outer, context, iid, &object);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(GetLastError());
    put(" null=");
    put_hex(object == NULL);
    put(" kept=");
    put_hex(object == FILL);
    put("\r\n");
    return hr == 0 ? object : NULL;
}

static void make(const char *name, const GUID *clsid, void *outer, DWORD context, const GUID *iid) {
    void *object = create(name, clsid, outer, context, iid);
    if (object != NULL) {
        put(name);
        line(".release", release(object));
    }
}

static void answer(const char *stage, const char *name, HRESULT hr) {
    put(stage);
    put(".");
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void query(const char *stage, const char *name, void *ds, const GUID *iid) {
    void *other = FILL;
    HRESULT hr;
    SetLastError(MARK);
    hr = ((QIFN)table(ds)[0])(ds, iid, &other);
    answer(stage, name, hr);
    put(stage);
    put(".");
    put(name);
    line(".same", other == ds);
    if (hr == 0) {
        put(stage);
        put(".");
        put(name);
        line(".release", release(other));
    }
}

/* 装置の全ての方法を一度ずつ (AddRef・Release・Initialize を除く)。 */
static void methods(const char *stage, void *ds, HWND window) {
    void **vt = table(ds);
    DWORD desc[9];
    DWORD caps[24];
    DWORD config = 0xCCCCCCCCu;
    void *buffer = FILL;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 9; i++) {
        desc[i] = 0;
    }
    desc[0] = 0x14;
    desc[1] = 1;
    SetLastError(MARK);
    hr = ((CSB)vt[3])(ds, desc, &buffer, NULL);
    answer(stage, "create_buffer", hr);
    put(stage);
    line(".create_buffer.null", buffer == NULL);
    put(stage);
    line(".create_buffer.kept", buffer == FILL);
    if (hr == 0) {
        release(buffer);
    }
    desc[0] = 0x24;
    buffer = FILL;
    SetLastError(MARK);
    hr = ((CSB)vt[3])(ds, desc, &buffer, NULL);
    answer(stage, "create_buffer24", hr);
    if (hr == 0) {
        release(buffer);
    }
    for (i = 0; i < 24; i++) {
        caps[i] = 0;
    }
    caps[0] = sizeof caps;
    SetLastError(MARK);
    answer(stage, "caps", ((ONEFN)vt[4])(ds, caps));
    put(stage);
    line(".caps.flags", caps[1]);
    buffer = FILL;
    SetLastError(MARK);
    answer(stage, "duplicate", ((DUPFN)vt[5])(ds, NULL, &buffer));
    put(stage);
    line(".duplicate.null", buffer == NULL);
    SetLastError(MARK);
    answer(stage, "coop", ((COOP)vt[6])(ds, window, 2));
    SetLastError(MARK);
    answer(stage, "compact", ((NOARG)vt[7])(ds));
    SetLastError(MARK);
    answer(stage, "get_speaker", ((ONEFN)vt[8])(ds, &config));
    put(stage);
    line(".get_speaker.kept", config == 0xCCCCCCCCu);
    SetLastError(MARK);
    answer(stage, "set_speaker", ((SETFN)vt[9])(ds, 0));
}

static void device(const char *stage, const GUID *clsid, const GUID *iid, HWND window) {
    void *ds = create(stage, clsid, NULL, 1, iid);
    if (ds == NULL) {
        return;
    }
    put(stage);
    line(".addref", ((REFFN)table(ds)[1])(ds));
    put(stage);
    line(".release", release(ds));
    query(stage, "raw_ds", ds, &IID_DS);
    query(stage, "raw_ds8", ds, &IID_DS8);
    query(stage, "raw_unknown", ds, &IID_UNKNOWN);
    query(stage, "raw_buffer", ds, &IID_DSB);
    methods(stage, ds, window);
    SetLastError(MARK);
    answer(stage, "initialize", ((ONEFN)table(ds)[10])(ds, NULL));
    SetLastError(MARK);
    answer(stage, "initialize_again", ((ONEFN)table(ds)[10])(ds, NULL));
    put(stage);
    put(".ready\r\n");
    query(stage, "ds", ds, &IID_DS);
    query(stage, "ds8", ds, &IID_DS8);
    query(stage, "unknown", ds, &IID_UNKNOWN);
    methods(stage, ds, window);
    put(stage);
    line(".last", release(ds));
}

/* DirectSoundCreate の装置の GetSpeakerConfig の後の最後のエラー (二回)。 */
static void speaker(const char *stage) {
    void *ds = NULL;
    DWORD config = 0;
    HRESULT hr = DirectSoundCreate(NULL, &ds, NULL);
    answer(stage, "made", hr);
    if (hr != 0) {
        return;
    }
    SetLastError(MARK);
    answer(stage, "speaker", ((ONEFN)table(ds)[8])(ds, &config));
    SetLastError(MARK);
    answer(stage, "speaker_again", ((ONEFN)table(ds)[8])(ds, &config));
    put(stage);
    line(".release", release(ds));
}

void entry(void) {
    HINSTANCE module;
    WNDCLASSA wc;
    HWND window;
    HRESULT hr;
    void *block;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("comdsound: start\r\n");
    module = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = module;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeComDsound";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeComDsound", "comdsound", WS_POPUP, 100, 100, 160, 120, NULL, NULL, module, NULL);
    line("window", window != NULL);
    make("cold", &CLSID_DS, NULL, 1, &IID_DS);
    make("cold_again", &CLSID_DS, NULL, 1, &IID_DS);
    speaker("create.cold");
    hr = CoInitialize(NULL);
    line("init", (DWORD)hr);
    block = create_silent("first", &CLSID_DS, &IID_DS);
    if (block != NULL) {
        line("first.release", release(block));
    }
    make("second", &CLSID_DS, NULL, 1, &IID_DS);
    make("all", &CLSID_DS, NULL, 0x17, &IID_DS);
    make("handler", &CLSID_DS, NULL, 2, &IID_DS);
    make("local", &CLSID_DS, NULL, 4, &IID_DS);
    make("context0", &CLSID_DS, NULL, 0, &IID_DS);
    make("outer", &CLSID_DS, (void *)window, 1, &IID_DS);
    make("unknown", &CLSID_DS, NULL, 1, &IID_UNKNOWN);
    make("ds8", &CLSID_DS, NULL, 1, &IID_DS8);
    make("buffer", &CLSID_DS, NULL, 1, &IID_DSB);
    make("eight", &CLSID_DS8, NULL, 1, &IID_DS8);
    make("eight_ds", &CLSID_DS8, NULL, 1, &IID_DS);
    SetLastError(MARK);
    hr = CoCreateInstance(&CLSID_DS, NULL, 1, &IID_DS, NULL);
    answer("null", "out", hr);
    speaker("create.warm");
    device("seven", &CLSID_DS, &IID_DS, window);
    device("eight", &CLSID_DS8, &IID_DS8, window);
    SetLastError(MARK);
    block = CoTaskMemAlloc(40);
    put("alloc=");
    put_hex(block != NULL);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    SetLastError(MARK);
    CoTaskMemFree(block);
    line("free.error", GetLastError());
    SetLastError(MARK);
    CoTaskMemFree(NULL);
    line("free_null.error", GetLastError());
    SetLastError(MARK);
    CoUninitialize();
    line("uninit.error", GetLastError());
    make("after", &CLSID_DS, NULL, 1, &IID_DS);
    DestroyWindow(window);
    put("comdsound: end\r\n");
    ExitProcess(42);
}
