/*
 * DirectSoundCreate・DirectSoundCreate8・IDirectSound::Initialize に渡す装置の GUID (体験版 4025 は 16 バイトとも 0 の GUID で作る)。
 * 無い (NULL)、全て 0、既定の再生・録音・通話の決まった GUID、列挙で最初に得た装置の GUID、どれでもない GUID の行列と、
 * 出力先 NULL・集約との先後。
 *
 * 各呼び出しの前に最後のエラーを 1234、出力先を 0xCCCCCCCC にする。実行のたびに変わる値 (番地) と機械で変わる値 (装置の GUID) は書かない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

#define MARK 1234u
#define FILL ((void *)0xCCCCCCCCu)

static const GUID CLSID_DS = {0x47d4d946, 0x62e8, 0x11cf, {0x93, 0xbc, 0x44, 0x45, 0x53, 0x54, 0x00, 0x00}};
static const GUID IID_DS = {0x279afa83, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID ZERO = {0, 0, 0, {0, 0, 0, 0, 0, 0, 0, 0}};
static const GUID PLAYBACK = {0xdef00000, 0x9c6d, 0x47ed, {0xaa, 0xf1, 0x4d, 0xda, 0x8f, 0x2b, 0x5c, 0x03}};
static const GUID CAPTURE = {0xdef00001, 0x9c6d, 0x47ed, {0xaa, 0xf1, 0x4d, 0xda, 0x8f, 0x2b, 0x5c, 0x03}};
static const GUID VOICE = {0xdef00002, 0x9c6d, 0x47ed, {0xaa, 0xf1, 0x4d, 0xda, 0x8f, 0x2b, 0x5c, 0x03}};
static const GUID VOICE_CAPTURE = {0xdef00003, 0x9c6d, 0x47ed, {0xaa, 0xf1, 0x4d, 0xda, 0x8f, 0x2b, 0x5c, 0x03}};
static const GUID OTHER = {0x12345678, 0x1234, 0x5678, {1, 2, 3, 4, 5, 6, 7, 8}};
static GUID listed;
static BOOL found;

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HRESULT WINAPI CoInitialize(LPVOID reserved);
IMPORT void WINAPI CoUninitialize(void);
IMPORT HRESULT WINAPI CoCreateInstance(const GUID *clsid, void *outer, DWORD context, const GUID *iid, void **object);

typedef HRESULT(WINAPI *MAKE)(const GUID *device, void **object, void *outer);
typedef BOOL(WINAPI *EACH)(GUID *device, const char *text, const char *module, void *context);
typedef HRESULT(WINAPI *ENUMERATE)(EACH each, void *context);
typedef DWORD(WINAPI *REFFN)(void *self);
typedef HRESULT(WINAPI *ONEFN)(void *self, const void *arg);

static BOOL WINAPI each(GUID *device, const char *text, const char *module, void *context) {
    (void)text;
    (void)module;
    (void)context;
    if (device == NULL) {
        return TRUE;
    }
    listed = *device;
    found = TRUE;
    return FALSE;
}

static void answer(const char *stage, const char *name, HRESULT hr) {
    DWORD error = GetLastError();
    put(stage);
    put(".");
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(" error=");
    put_hex(error);
}

static void make(MAKE create, const char *stage, const char *name, const GUID *device, void *outer, BOOL to) {
    void *object = FILL;
    DWORD caps[24];
    DWORD i;
    HRESULT hr;
    SetLastError(MARK);
    hr = create(device, to ? &object : NULL, outer);
    answer(stage, name, hr);
    put(" null=");
    put_hex(object == NULL);
    put(" kept=");
    put_hex(object == FILL);
    if (hr == 0 && to) {
        for (i = 0; i < 24; i++) {
            ((volatile DWORD *)caps)[i] = 0;
        }
        caps[0] = sizeof caps;
        put(" caps=");
        put_hex((DWORD)((ONEFN)(*(void ***)object)[4])(object, caps));
        put(",");
        put_hex(caps[1]);
        put(" release=");
        put_hex(((REFFN)(*(void ***)object)[2])(object));
    }
    put("\r\n");
}

static void matrix(MAKE create, const char *stage) {
    make(create, stage, "none", NULL, NULL, TRUE);
    make(create, stage, "zero", &ZERO, NULL, TRUE);
    make(create, stage, "zero_again", &ZERO, NULL, TRUE);
    make(create, stage, "playback", &PLAYBACK, NULL, TRUE);
    make(create, stage, "voice", &VOICE, NULL, TRUE);
    make(create, stage, "listed", &listed, NULL, TRUE);
    make(create, stage, "capture", &CAPTURE, NULL, TRUE);
    make(create, stage, "voice_capture", &VOICE_CAPTURE, NULL, TRUE);
    make(create, stage, "other", &OTHER, NULL, TRUE);
    make(create, stage, "zero_outer", &ZERO, FILL, TRUE);
    make(create, stage, "zero_nowhere", &ZERO, NULL, FALSE);
    make(create, stage, "other_outer", &OTHER, FILL, TRUE);
    make(create, stage, "other_nowhere", &OTHER, NULL, FALSE);
    make(create, stage, "outer_nowhere", &ZERO, FILL, FALSE);
}

/* 作ったままの装置を、GUID を渡して使えるようにする。 */
static void initialize(const char *name, const GUID *device) {
    void *object = NULL;
    HRESULT hr = CoCreateInstance(&CLSID_DS, NULL, 1, &IID_DS, &object);
    if (hr != 0) {
        line(name, (DWORD)hr);
        return;
    }
    SetLastError(MARK);
    answer("initialize", name, ((ONEFN)(*(void ***)object)[10])(object, device));
    SetLastError(MARK);
    put(" ");
    answer("again", name, ((ONEFN)(*(void ***)object)[10])(object, &ZERO));
    put(" release=");
    put_hex(((REFFN)(*(void ***)object)[2])(object));
    put("\r\n");
}

void entry(void) {
    HANDLE dsound;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dsguid: start\r\n");
    dsound = LoadLibraryA("dsound.dll");
    hr = ((ENUMERATE)GetProcAddress(dsound, "DirectSoundEnumerateA"))(each, NULL);
    line("enumerate", (DWORD)hr);
    line("found", (DWORD)found);
    matrix((MAKE)GetProcAddress(dsound, "DirectSoundCreate"), "seven");
    matrix((MAKE)GetProcAddress(dsound, "DirectSoundCreate8"), "eight");
    line("init", (DWORD)CoInitialize(NULL));
    initialize("none", NULL);
    initialize("zero", &ZERO);
    initialize("playback", &PLAYBACK);
    initialize("voice", &VOICE);
    initialize("listed", &listed);
    initialize("capture", &CAPTURE);
    initialize("other", &OTHER);
    CoUninitialize();
    put("dsguid: exit\r\n");
    ExitProcess(42);
}
