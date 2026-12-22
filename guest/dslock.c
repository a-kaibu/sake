/*
 * IDirectSoundBuffer::Lock・Unlock の、二つめの部分の出力先が NULL のときと旗の測定 (体験版 e155、NeXAS。二つとも NULL で
 * バッファの全体を錠する)。
 *
 * 256 バイトのモノラル 8 ビットの二次バッファで、行ごとに出力先を 0xAAAAAAAA に戻し、返す値と、一つめの部分の始まりの位置
 * (初めの錠の番地からの差) と長さ、二つめの部分があるかと長さを書く。番地は書かない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *DSCREATE)(const void *guid, void **out, void *outer);
typedef DWORD(WINAPI *RELF)(void *self);
typedef HRESULT(WINAPI *COOP)(void *self, HWND hwnd, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, void *desc, void **out, void *outer);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD at, DWORD bytes, void **p1, DWORD *b1, void **p2, DWORD *b2, DWORD flags);
typedef HRESULT(WINAPI *UNLOCK)(void *self, void *p1, DWORD b1, void *p2, DWORD b2);

#define BYTES 0x100u
#define UNTOUCHED 0xAAAAAAAAu
/* 渡す出力先のビット。 */
#define P1 1u
#define B1 2u
#define P2 4u
#define B2 8u
#define ALL 15u

static BYTE *start;

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void lock(void *buffer, const char *name, DWORD at, DWORD bytes, DWORD outs, DWORD flags) {
    void *p1 = (void *)UNTOUCHED;
    void *p2 = (void *)UNTOUCHED;
    DWORD b1 = UNTOUCHED;
    DWORD b2 = UNTOUCHED;
    HRESULT hr;
    SetLastError(1234);
    hr = ((LOCK)(*(void ***)buffer)[11])(buffer, at, bytes, outs & P1 ? &p1 : NULL, outs & B1 ? &b1 : NULL,
                                         outs & P2 ? &p2 : NULL, outs & B2 ? &b2 : NULL, flags);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    field(" error=", GetLastError());
    if (hr == 0 && start == NULL) {
        start = p1;
    }
    field(" p1=", (DWORD)p1 == UNTOUCHED || p1 == NULL ? (DWORD)p1 : (DWORD)((BYTE *)p1 - start));
    field(" b1=", b1);
    field(" p2=", (DWORD)p2 == UNTOUCHED || p2 == NULL ? (DWORD)p2 : (DWORD)((BYTE *)p2 - start));
    field(" b2=", b2);
    put("\r\n");
    if (hr == 0) {
        put(name);
        put(".unlock=");
        put_hex((DWORD)((UNLOCK)(*(void ***)buffer)[19])(buffer, p1, b1 == UNTOUCHED ? 0 : b1,
                                                       (DWORD)p2 == UNTOUCHED ? NULL : p2, b2 == UNTOUCHED ? 0 : b2));
        put("\r\n");
    }
}

static void device(const char *entry_name) {
    static WORD wfx[9] = {1, 1, 0x5622, 0, 0x5622, 0, 1, 8, 0};
    static DWORD desc[9];
    static WNDCLASSA wc;
    HANDLE dll = LoadLibraryA("dsound.dll");
    DSCREATE create = (DSCREATE)GetProcAddress(dll, entry_name);
    HWND window;
    void *ds = NULL;
    void *buffer = NULL;
    put(entry_name);
    put("\r\n");
    start = NULL;
    line("create", (DWORD)create(NULL, &ds, NULL));
    if (ds == NULL) {
        return;
    }
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDsLock";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDsLock", "SakeDsLock", 0x80000000u, 0, 0, 0x40, 0x40, NULL, NULL, wc.instance, NULL);
    line("coop", (DWORD)((COOP)(*(void ***)ds)[6])(ds, window, 2));
    desc[0] = sizeof desc;
    desc[2] = BYTES;
    desc[4] = (DWORD)wfx;
    line("buffer", (DWORD)((CSB)(*(void ***)ds)[3])(ds, desc, &buffer, NULL));
    if (buffer != NULL) {
        lock(buffer, "all", 0, BYTES, ALL, 0);
        lock(buffer, "all.no_second", 0, BYTES, P1 | B1, 0);
        lock(buffer, "part.no_second", 0x40, 0x20, P1 | B1, 0);
        lock(buffer, "wrap", 0xC0, 0x80, ALL, 0);
        lock(buffer, "wrap.no_second", 0xC0, 0x80, P1 | B1, 0);
        lock(buffer, "wrap.no_second_length", 0xC0, 0x80, P1 | B1 | P2, 0);
        lock(buffer, "wrap.no_second_pointer", 0xC0, 0x80, P1 | B1 | B2, 0);
        lock(buffer, "all.no_second_length", 0, BYTES, P1 | B1 | P2, 0);
        lock(buffer, "all.no_second_pointer", 0, BYTES, P1 | B1 | B2, 0);
        lock(buffer, "no_first_pointer", 0, BYTES, B1 | P2 | B2, 0);
        lock(buffer, "no_first_length", 0, BYTES, P1 | P2 | B2, 0);
        lock(buffer, "none", 0, BYTES, 0, 0);
        lock(buffer, "entire", 0, 0, ALL, 2);
        lock(buffer, "entire.no_second", 0, 0, P1 | B1, 2);
        lock(buffer, "entire.offset", 0x40, 0x10, ALL, 2);
        lock(buffer, "from_cursor", 0x40, 0x10, ALL, 1);
        lock(buffer, "bad_flag", 0, 0x10, ALL, 4);
        lock(buffer, "bad.no_second", BYTES, 0x10, P1 | B1, 0);
        lock(buffer, "zero.no_second", 0, 0, P1 | B1, 0);
        line("buffer.release", ((RELF)(*(void ***)buffer)[2])(buffer));
    }
    line("release", ((RELF)(*(void ***)ds)[2])(ds));
    DestroyWindow(window);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dslock: start\r\n");
    device("DirectSoundCreate8");
    device("DirectSoundCreate");
    put("dslock: end\r\n");
    ExitProcess(42);
}
