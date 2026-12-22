/*
 * DirectSoundCreate の一次バッファの縦断シナリオ。体験版 a3fd は協調レベル 3 (EXCLUSIVE) を据え、0x24 バイトの DSBUFFERDESC
 * (flags は PRIMARYBUFFER だけ) で一次バッファを作り、SetFormat (44100 Hz・16 ビット・2 チャンネル)、Lock(0, 0x10000)、
 * Play(0, 0, DSBPLAY_LOOPING) の順に呼ぶ。
 *
 * 協調レベル 1・2・3 と据えないとき (0 と書く) のそれぞれで、同じ順に呼んで答えを書く。
 */
#include "out.h"
#include "gdi.h"

typedef DWORD HRESULT;
typedef HRESULT(WINAPI *CREATE)(const void *guid, void **made, void *outer);
typedef HRESULT(WINAPI *COOP)(void *self, HWND window, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, const void *desc, void **made, void *outer);
typedef HRESULT(WINAPI *SETFORMAT)(void *self, const void *format);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD offset, DWORD bytes, void **first, DWORD *first_bytes, void **second,
                              DWORD *second_bytes, DWORD flags);
typedef HRESULT(WINAPI *PLAY)(void *self, DWORD reserved, DWORD priority, DWORD flags);
typedef HRESULT(WINAPI *DWORDOUT)(void *self, DWORD *value);
typedef HRESULT(WINAPI *PLAIN)(void *self);

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef struct {
    WORD tag;
    WORD channels;
    DWORD rate;
    DWORD bytes_per_second;
    WORD align;
    WORD bits;
    WORD extra;
} WAVEFORMATEX;

static void *method(void *object, int index) {
    return (*(void ***)object)[index];
}

static void at(DWORD level, const char *name, DWORD value) {
    put("level");
    put_hex(level);
    put(".");
    line(name, value);
}

static void lock(DWORD level, const char *name, void *buffer, DWORD bytes) {
    void *first = (void *)0x5555;
    void *second = (void *)0x5555;
    DWORD first_bytes = 0x5555;
    DWORD second_bytes = 0x5555;
    HRESULT result = ((LOCK)method(buffer, 11))(buffer, 0, bytes, &first, &first_bytes, &second, &second_bytes, 0);
    at(level, name, result);
    if (result != 0) {
        at(level, "lock.first", (DWORD)first);
        at(level, "lock.first_bytes", first_bytes);
        at(level, "lock.second", (DWORD)second);
        at(level, "lock.second_bytes", second_bytes);
    }
}

static void scenario(CREATE create, HWND window, DWORD level) {
    void *device = NULL;
    void *buffer = NULL;
    DWORD desc[9];
    WAVEFORMATEX format;
    DWORD status = 0x5555;
    int i;
    at(level, "create", create(NULL, &device, NULL));
    if (level != 0) {
        at(level, "coop", ((COOP)method(device, 6))(device, window, level));
    }
    for (i = 0; i < 9; i++) {
        desc[i] = 0;
    }
    desc[0] = 0x24;
    desc[1] = 1;
    at(level, "primary", ((CSB)method(device, 3))(device, desc, &buffer, NULL));
    if (buffer != NULL) {
        format.tag = 1;
        format.channels = 2;
        format.rate = 44100;
        format.bytes_per_second = 176400;
        format.align = 4;
        format.bits = 16;
        format.extra = 0;
        at(level, "setformat", ((SETFORMAT)method(buffer, 14))(buffer, &format));
        lock(level, "lock.over", buffer, 0x10000);
        lock(level, "lock.whole", buffer, 0x8000);
        lock(level, "lock.zero", buffer, 0);
        at(level, "restore", ((PLAIN)method(buffer, 20))(buffer));
        at(level, "play.once", ((PLAY)method(buffer, 12))(buffer, 0, 0, 0));
        at(level, "play.loop", ((PLAY)method(buffer, 12))(buffer, 0, 0, 1));
        at(level, "status.hr", ((DWORDOUT)method(buffer, 9))(buffer, &status));
        at(level, "status", status);
        at(level, "stop", ((PLAIN)method(buffer, 18))(buffer));
        status = 0x5555;
        at(level, "stopped.hr", ((DWORDOUT)method(buffer, 9))(buffer, &status));
        at(level, "stopped", status);
        ((PLAIN)method(buffer, 2))(buffer);
    }
    ((PLAIN)method(device, 2))(device);
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    WNDCLASSA wc;
    HWND window;
    CREATE create;
    DWORD level;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    create = (CREATE)GetProcAddress(LoadLibraryA("dsound.dll"), "DirectSoundCreate");
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDsPrimary";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDsPrimary", "dsprimary", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    line("window", window != NULL);
    for (level = 0; level < 4; level++) {
        scenario(create, window, level);
    }
    put("dsprimary: exit\r\n");
    ExitProcess(42);
}
