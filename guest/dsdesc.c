/*
 * 体験版 4907 の音の装置の調べ方の縦断シナリオ (dsound)。DSOUND.dll を序数 (#1 DirectSoundCreate・#2 DirectSoundEnumerateA) で
 * 呼び、列挙した装置の GUID ごとに DirectSoundCreate で作り、0x24 バイトの DSBUFFERDESC で協調レベルを据えずに
 * 一次バッファ (旗 PRIMARY と CTRL3D・CTRLFREQUENCY・CTRLPAN・CTRLVOLUME の組) と二次バッファを作る。
 *
 * 装置の数・名前・GUID は機械で変わるので書かない (列挙の全ての GUID で同じ答えかだけを書く)。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *DSCREATE)(const void *guid, void **out, void *outer);
typedef BOOL(CALLBACK *DSENUMCB)(void *guid, LPCSTR description, LPCSTR module, void *context);
typedef HRESULT(WINAPI *DSENUM)(DSENUMCB callback, void *context);
typedef DWORD(WINAPI *RELF)(void *self);
typedef HRESULT(WINAPI *COOP)(void *self, HWND hwnd, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, void *desc, void **out, void *outer);
typedef HRESULT(WINAPI *CAPS)(void *self, void *caps);
typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);

static const DWORD IID_DS8[4] = {0xc50a7e93, 0x4834f395, 0xa97ff69e, 0x6609e59d};

static DWORD guids[16][4];
static int count;
static int nulls;

static BOOL CALLBACK found(void *guid, LPCSTR description, LPCSTR module, void *context) {
    (void)description;
    (void)module;
    (void)context;
    if (guid == NULL) {
        nulls++;
    } else if (count < 16) {
        int i;
        for (i = 0; i < 4; i++) {
            guids[count][i] = ((const DWORD *)guid)[i];
        }
        count++;
    }
    return TRUE;
}

static void release(void *object) {
    if (object != NULL) {
        ((RELF)(*(void ***)object)[2])(object);
    }
}

static void *make(void *ds, const char *name, DWORD size, DWORD flags, DWORD bytes, void *wfx, int print) {
    DWORD desc[9];
    void *buffer = NULL;
    HRESULT hr;
    int i;
    for (i = 0; i < 9; i++) {
        desc[i] = 0;
    }
    desc[0] = size;
    desc[1] = flags;
    desc[2] = bytes;
    desc[4] = (DWORD)wfx;
    hr = ((CSB)(*(void ***)ds)[3])(ds, desc, &buffer, NULL);
    if (print) {
        DWORD caps[5];
        put(name);
        put(" size=");
        put_hex(size);
        put(" flags=");
        put_hex(flags);
        put(" hr=");
        put_hex((DWORD)hr);
        put(" made=");
        put_hex((DWORD)(buffer != NULL));
        if (buffer != NULL) {
            caps[0] = 0x14;
            hr = ((CAPS)(*(void ***)buffer)[3])(buffer, caps);
            put(" caps=");
            put_hex((DWORD)hr);
            put(",");
            put_hex(caps[1]);
            put(",");
            put_hex(caps[2]);
        }
        put("\r\n");
    }
    return buffer;
}

/* 一次バッファの旗の組: CTRL3D 0x10・CTRLFREQUENCY 0x20・CTRLPAN 0x40・CTRLVOLUME 0x80 の全ての組と、PRIMARY で意味の無い旗。 */
static void primaries(void *ds, const char *name, DWORD size) {
    static const DWORD more[] = {4, 8, 2, 0x100, 0x200, 0x4000, 0x8000, 0x10000, 0x40000, 0x40, 0x80};
    DWORD i;
    for (i = 0; i < 16; i++) {
        release(make(ds, name, size, 1 | (i << 4), 0, NULL, 1));
    }
    for (i = 0; i < sizeof more / sizeof more[0]; i++) {
        release(make(ds, name, size, 1 | more[i], 0, NULL, 1));
    }
}

void entry(void) {
    HINSTANCE instance;
    WNDCLASSA wc;
    HWND window;
    HANDLE dsound;
    DSCREATE create;
    DSENUM enumerate;
    void *ds = NULL;
    void *buffer;
    HRESULT hr;
    int i, good;
    static WORD wfx[9] = {1, 2, 44100, 0, 0xB110, 2, 4, 16, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dsdesc: start\r\n");
    instance = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDsdesc";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDsdesc", "dsdesc", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    dsound = LoadLibraryA("dsound.dll");
    create = (DSCREATE)GetProcAddress(dsound, (LPCSTR)1);
    enumerate = (DSENUM)GetProcAddress(dsound, (LPCSTR)2);
    line("ordinal1", create == (DSCREATE)GetProcAddress(dsound, "DirectSoundCreate"));
    line("ordinal2", enumerate == (DSENUM)GetProcAddress(dsound, "DirectSoundEnumerateA"));
    line("enumerate", (DWORD)enumerate(found, NULL));
    line("first_null", nulls == 1);
    line("some", count > 0);
    good = 1;
    for (i = 0; i < count; i++) {
        void *each = NULL;
        hr = create(guids[i], &each, NULL);
        if (hr != 0 || each == NULL) {
            good = 0;
            line("guid.hr", (DWORD)hr);
        } else {
            void *none = (void *)1;
            DWORD caps[24];
            caps[0] = 0x60;
            hr = ((CAPS)(*(void ***)each)[4])(each, caps);
            good = good && hr == 0;
            hr = ((QIFN)(*(void ***)each)[0])(each, IID_DS8, &none);
            good = good && hr == (HRESULT)0x80004002 && none == NULL;
        }
        release(each);
    }
    line("guids_all_good", good);
    {
        DWORD unknown[4] = {0x12345678, 0x11111111, 0x22222222, 0x33333333};
        void *each = (void *)1;
        hr = create(unknown, &each, NULL);
        put("guid.unknown=");
        put_hex((DWORD)hr);
        put(" out=");
        put_hex((DWORD)each);
        put("\r\n");
    }
    hr = create(NULL, &ds, NULL);
    line("create", (DWORD)hr);
    if (ds == NULL) {
        ExitProcess(42);
    }
    release(make(ds, "uncoop.primary", 0x24, 5, 0, NULL, 1));
    release(make(ds, "uncoop.second", 0x24, 0, 441000, wfx, 1));
    release(make(ds, "uncoop.second", 0x14, 0, 441000, wfx, 1));
    line("coop3", (DWORD)((COOP)(*(void ***)ds)[6])(ds, window, 3));
    primaries(ds, "primary", 0x24);
    primaries(ds, "primary", 0x14);
    buffer = make(ds, "kept", 0x24, 0xC1, 0, NULL, 1);
    if (buffer != NULL) {
        LONG value = 0x55;
        void **vt = *(void ***)buffer;
        line("format", (DWORD)((CAPS)vt[14])(buffer, wfx));
        line("getvolume", (DWORD)((CAPS)vt[6])(buffer, &value));
        line("volume", (DWORD)value);
        line("getpan", (DWORD)((CAPS)vt[7])(buffer, &value));
        line("pan", (DWORD)value);
        line("getfrequency", (DWORD)((CAPS)vt[8])(buffer, &value));
        line("frequency", (DWORD)value);
    }
    release(buffer);
    line("ds-release", ((RELF)(*(void ***)ds)[2])(ds));
    /* DirectSoundCreate8 の装置も同じ GUID と旗を受けるか。 */
    create = (DSCREATE)GetProcAddress(dsound, "DirectSoundCreate8");
    good = 1;
    for (i = 0; i < count; i++) {
        void *each = NULL;
        good = good && create(guids[i], &each, NULL) == 0 && each != NULL;
        release(each);
    }
    line("eight.guids_all_good", good);
    {
        DWORD unknown[4] = {0x12345678, 0x11111111, 0x22222222, 0x33333333};
        void *each = (void *)1;
        put("eight.guid.unknown=");
        put_hex((DWORD)create(unknown, &each, NULL));
        put(" out=");
        put_hex((DWORD)each);
        put("\r\n");
    }
    ds = NULL;
    line("eight.create", (DWORD)create(NULL, &ds, NULL));
    if (ds != NULL) {
        primaries(ds, "eight.primary", 0x24);
        line("eight.release", ((RELF)(*(void ***)ds)[2])(ds));
    }
    put("dsdesc: end\r\n");
    ExitProcess(42);
}
