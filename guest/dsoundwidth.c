/*
 * DirectSound の全ての関数を、番地の幅で形の変わる構造体 (DSBUFFERDESC・DSBPOSITIONNOTIFY) と書き戻すポインタを使って呼ぶ。
 * 32 ビットと x64 の両方で組む。出力は HRESULT と、機械と実行で変わらない値だけ。
 */
#include "out.h"
#include "user.h"

typedef unsigned short WORD;
typedef LONG HRESULT;

typedef struct {
    DWORD a;
    WORD b, c;
    unsigned char d[8];
} GUID_;

typedef struct {
    DWORD size, flags, bytes, reserved;
    void *format;
    GUID_ algorithm;
} DESC;

typedef struct {
    DWORD offset;
    HANDLE event;
} NOTE;

#define SHORT_DESC ((DWORD)(16 + sizeof(void *)))
#define METHOD(object, at, type) ((type)(*(void ***)(object))[at])

typedef HRESULT(WINAPI *Query)(void *, const GUID_ *, void **);
typedef DWORD(WINAPI *Unary)(void *);
typedef HRESULT(WINAPI *Plain)(void *);
typedef HRESULT(WINAPI *One)(void *, void *);
typedef HRESULT(WINAPI *Number)(void *, DWORD);
typedef HRESULT(WINAPI *Coop)(void *, HWND, DWORD);
typedef HRESULT(WINAPI *Make)(void *, const DESC *, void **, void *);
typedef HRESULT(WINAPI *Duplicate)(void *, void *, void **);
typedef HRESULT(WINAPI *Two)(void *, DWORD *, DWORD *);
typedef HRESULT(WINAPI *Format)(void *, void *, DWORD, DWORD *);
typedef HRESULT(WINAPI *Init)(void *, void *, const DESC *);
typedef HRESULT(WINAPI *Lock)(void *, DWORD, DWORD, void **, DWORD *, void **, DWORD *, DWORD);
typedef HRESULT(WINAPI *Unlock)(void *, void *, DWORD, void *, DWORD);
typedef HRESULT(WINAPI *Play)(void *, DWORD, DWORD, DWORD);
typedef HRESULT(WINAPI *Notify)(void *, DWORD, const NOTE *);
typedef BOOL(WINAPI *Each)(const void *, const char *, const char *, void *);

typedef HRESULT(WINAPI *Create)(const GUID_ *, void **, void *);
typedef HRESULT(WINAPI *Enumerate)(Each, void *);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HWND WINAPI GetDesktopWindow(void);
IMPORT HANDLE WINAPI CreateEventA(void *attributes, BOOL manual, BOOL initial, LPCSTR name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD millis);

static const GUID_ IID_UNKNOWN_ = {0x00000000, 0x0000, 0x0000, {0xc0, 0, 0, 0, 0, 0, 0, 0x46}};
static const GUID_ IID_DS8_ = {0xc50a7e93, 0xf395, 0x4834, {0x9e, 0xf6, 0x7f, 0xa9, 0x9d, 0xe5, 0x09, 0x66}};
static const GUID_ IID_DSB_ = {0x279afa85, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID_ IID_NOTIFY_ = {0xb0210783, 0x89cd, 0x11d0, {0xaf, 0x08, 0x00, 0xa0, 0xc9, 0x25, 0xcd, 0x16}};
static const GUID_ IID_BOGUS_ = {0xdeadbeef, 0x1234, 0x5678, {0x90, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67}};

/* PCM 16 ビットステレオ 44100 Hz の WAVEFORMATEX (18 バイト)。 */
static const WORD wave[9] = {1, 2, 44100 & 0xffff, 0, 176400 & 0xffff, 176400 >> 16, 4, 16, 0};

static void result(const char *name, HRESULT hr) {
    line(name, (DWORD)hr);
}

static DWORD seen;

static BOOL WINAPI each(const void *device, const char *description, const char *module, void *context) {
    if (seen == 0) {
        line("enum.null_guid", device == NULL);
        line("enum.described", description != NULL && description[0] != 0);
        line("enum.module", module != NULL);
        line("enum.context", context == (void *)0x12345678);
    }
    seen++;
    return 0;
}

static DESC describe(DWORD size, DWORD flags, DWORD bytes, const void *format) {
    DESC desc = {0};
    desc.size = size;
    desc.flags = flags;
    desc.bytes = bytes;
    desc.format = (void *)format;
    return desc;
}

/* QueryInterface して、得たポインタが元と同じかを書き、得た参照を手放す。 */
static void query(void *object, const char *name, const GUID_ *iid) {
    void *found = (void *)0x5555;
    result(name, METHOD(object, 0, Query)(object, iid, &found));
    line("  null", found == NULL);
    line("  same", found == object);
    if (found != NULL) {
        line("  release", METHOD(found, 2, Unary)(found));
    }
}

static void speakers(void *ds) {
    static const DWORD tried[] = {0,       1,          2,          3,          4,          5,
                                  6,       7,          8,          9,          10,         0x100,
                                  0x140000, 0x140001, 0x140004, 0x0a0004, 0xffffffff,
                                  0x040004, 0x050004, 0xb40004, 0xb50004, 0x0a0000, 0x0a0002,
                                  0x0a0005, 0x0a0006, 0x01000004, 0x0b,   0x0204};
    DWORD first = 0x5555, value = 0x5555;
    int i;
    result("speakers", METHOD(ds, 8, One)(ds, &first));
    line("  value", first);
    for (i = 0; i < (int)(sizeof(tried) / sizeof(tried[0])); i++) {
        line("set", tried[i]);
        result("  result", METHOD(ds, 9, Number)(ds, tried[i]));
        value = 0x5555;
        METHOD(ds, 8, One)(ds, &value);
        line("  value", value);
    }
    result("restore speakers", METHOD(ds, 9, Number)(ds, first));
}

static void make(void *ds, const char *name, DESC desc, void **buffer) {
    *buffer = (void *)0x5555;
    result(name, METHOD(ds, 3, Make)(ds, &desc, buffer, NULL));
    line("  null", *buffer == NULL);
    line("  kept", *buffer == (void *)0x5555);
}

static void controls(void *buffer) {
    DWORD value = 0x5555, second = 0x5555, written = 0x5555;
    DWORD caps[5] = {20, 0, 0, 0, 0};
    unsigned char format[24];
    result("caps", METHOD(buffer, 3, One)(buffer, caps));
    line("  bytes", caps[2]);
    result("position", METHOD(buffer, 4, Two)(buffer, &value, &second));
    result("format", METHOD(buffer, 5, Format)(buffer, format, 18, &written));
    line("  written", written);
    line("  channels", format[2]);
    result("set volume", METHOD(buffer, 15, Number)(buffer, (DWORD)-600));
    result("get volume", METHOD(buffer, 6, One)(buffer, &value));
    line("  value", value);
    result("set pan", METHOD(buffer, 16, Number)(buffer, 300));
    result("get pan", METHOD(buffer, 7, One)(buffer, &value));
    line("  value", value);
    result("set frequency", METHOD(buffer, 17, Number)(buffer, 22050));
    result("get frequency", METHOD(buffer, 8, One)(buffer, &value));
    line("  value", value);
    result("status", METHOD(buffer, 9, One)(buffer, &value));
    line("  value", value);
    result("set position", METHOD(buffer, 13, Number)(buffer, 0));
    result("restore", METHOD(buffer, 20, Plain)(buffer));
}

static void locks(void *buffer) {
    unsigned char *first = (void *)0x5555, *second = (void *)0x5555, *base;
    DWORD length = 0x5555, rest = 0x5555;
    result("lock", METHOD(buffer, 11, Lock)(buffer, 0, 64, (void **)&first, &length, (void **)&second, &rest, 0));
    base = first;
    line("  first", first != NULL);
    line("  length", length);
    line("  second null", second == NULL);
    line("  rest", rest);
    result("unlock", METHOD(buffer, 19, Unlock)(buffer, first, length, second, rest));
    result("lock wrapped", METHOD(buffer, 11, Lock)(buffer, 1600, 400, (void **)&first, &length, (void **)&second, &rest, 0));
    line("  first at", (DWORD)(first - base));
    line("  length", length);
    line("  second at base", second == base);
    line("  rest", rest);
    result("unlock wrapped", METHOD(buffer, 19, Unlock)(buffer, first, length, second, rest));
    first = (void *)0x5555;
    second = (void *)0x5555;
    result("lock outside", METHOD(buffer, 11, Lock)(buffer, 4000, 4, (void **)&first, &length, (void **)&second, &rest, 0));
    line("  first null", first == NULL);
    line("  second null", second == NULL);
}

static void notifications(void *buffer) {
    void *notify = NULL;
    HANDLE event = CreateEventA(NULL, 1, 0, NULL);
    NOTE notes[2];
    result("notify", METHOD(buffer, 0, Query)(buffer, &IID_NOTIFY_, &notify));
    if (notify == NULL) {
        return;
    }
    line("  add", METHOD(notify, 1, Unary)(notify));
    line("  release", METHOD(notify, 2, Unary)(notify));
    query(notify, "notify self", &IID_NOTIFY_);
    notes[0].offset = 400;
    notes[0].event = event;
    notes[1].offset = 0xffffffffu;
    notes[1].event = event;
    result("positions", METHOD(notify, 3, Notify)(notify, 2, notes));
    notes[1].offset = 1u << 20;
    result("positions outside", METHOD(notify, 3, Notify)(notify, 2, notes));
    notes[1].offset = 800;
    notes[1].event = NULL;
    result("positions no event", METHOD(notify, 3, Notify)(notify, 2, notes));
    result("play", METHOD(buffer, 12, Play)(buffer, 0, 0, 0));
    line("  waited", WaitForSingleObject(event, 5000));
    result("stop", METHOD(buffer, 18, Plain)(buffer));
    line("notify release", METHOD(notify, 2, Unary)(notify));
}

static void device(void *ds) {
    DWORD caps[24] = {96};
    void *buffer, *copy = (void *)0x5555;
    DESC desc;
    line("add", METHOD(ds, 1, Unary)(ds));
    line("release", METHOD(ds, 2, Unary)(ds));
    query(ds, "unknown", &IID_UNKNOWN_);
    query(ds, "eight", &IID_DS8_);
    query(ds, "bogus", &IID_BOGUS_);
    result("cooperative", METHOD(ds, 6, Coop)(ds, GetDesktopWindow(), 2));
    result("device caps", METHOD(ds, 4, One)(ds, caps));
    result("compact", METHOD(ds, 7, Plain)(ds));
    speakers(ds);
    result("initialize", METHOD(ds, 10, One)(ds, NULL));
    make(ds, "primary", describe(SHORT_DESC, 1, 0, NULL), &buffer);
    if (buffer != NULL && buffer != (void *)0x5555) {
        METHOD(buffer, 2, Unary)(buffer);
    }
    make(ds, "no format", describe(SHORT_DESC, 0, 1760, NULL), &buffer);
    make(ds, "zero size", describe(SHORT_DESC, 0, 0, wave), &buffer);
    make(ds, "primary format", describe(SHORT_DESC, 1, 0, wave), &buffer);
    make(ds, "primary bytes", describe(SHORT_DESC, 1, 1760, NULL), &buffer);
    make(ds, "full size", describe(sizeof(DESC), 0x1e0, 1760, wave), &buffer);
    if (buffer != NULL && buffer != (void *)0x5555) {
        line("  release", METHOD(buffer, 2, Unary)(buffer));
    }
    make(ds, "second", describe(SHORT_DESC, 0x1e0, 1760, wave), &buffer);
    if (buffer == NULL || buffer == (void *)0x5555) {
        return;
    }
    query(buffer, "buffer self", &IID_DSB_);
    query(buffer, "buffer unknown", &IID_UNKNOWN_);
    line("add", METHOD(buffer, 1, Unary)(buffer));
    line("release", METHOD(buffer, 2, Unary)(buffer));
    desc = describe(SHORT_DESC, 0x1e0, 1760, wave);
    result("buffer initialize", METHOD(buffer, 10, Init)(buffer, ds, &desc));
    result("set format", METHOD(buffer, 14, One)(buffer, (void *)wave));
    controls(buffer);
    locks(buffer);
    notifications(buffer);
    result("duplicate", METHOD(ds, 5, Duplicate)(ds, buffer, &copy));
    line("  other", copy != NULL && copy != buffer);
    if (copy != NULL && copy != (void *)0x5555) {
        line("  release", METHOD(copy, 2, Unary)(copy));
    }
    line("buffer release", METHOD(buffer, 2, Unary)(buffer));
}

void entry(void) {
    void *ds = NULL;
    DWORD certified = 0x5555;
    HANDLE library;
    Create DirectSoundCreate, DirectSoundCreate8;
    Enumerate DirectSoundEnumerateA;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    library = LoadLibraryA("dsound.dll");
    line("loaded", library != NULL);
    DirectSoundCreate = (Create)GetProcAddress(library, "DirectSoundCreate");
    DirectSoundCreate8 = (Create)GetProcAddress(library, "DirectSoundCreate8");
    DirectSoundEnumerateA = (Enumerate)GetProcAddress(library, "DirectSoundEnumerateA");
    result("enumerate", DirectSoundEnumerateA(each, (void *)0x12345678));
    line("enum.seen", seen);
    result("create", DirectSoundCreate(NULL, &ds, NULL));
    if (ds != NULL) {
        device(ds);
        line("device release", METHOD(ds, 2, Unary)(ds));
    }
    ds = NULL;
    result("create8", DirectSoundCreate8(NULL, &ds, NULL));
    if (ds != NULL) {
        device(ds);
        result("certify", METHOD(ds, 11, One)(ds, &certified));
        line("device release", METHOD(ds, 2, Unary)(ds));
    }
    ExitProcess(42);
}
