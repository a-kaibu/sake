/*
 * 長さがフレームの倍数でない二次バッファの測定 (体験版 a3fd。44100 Hz・16 ビット・2 チャンネルで 207999 バイトのバッファを作って
 * 再生する)。
 *
 * 形式と長さの組ごとに、GetCaps の長さ、終わりの前後の Lock、SetCurrentPosition の後の GetCurrentPosition、終わりまでの再生の後の
 * 状態と位置、ループの再生の間に見た位置が全てフレームの頭で長さの内かを書く。再生の途中の位置は実行ごとに違うので書かない。
 */
#include "out.h"
#include "gdi.h"

typedef DWORD HRESULT;
typedef HRESULT(WINAPI *CREATE)(const void *guid, void **made, void *outer);
typedef HRESULT(WINAPI *COOP)(void *self, HWND window, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, const void *desc, void **made, void *outer);
typedef HRESULT(WINAPI *DUP)(void *self, void *source, void **made);
typedef HRESULT(WINAPI *CAPS)(void *self, DWORD *caps);
typedef HRESULT(WINAPI *POSITION)(void *self, DWORD *play, DWORD *write);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD offset, DWORD bytes, void **first, DWORD *first_bytes, void **second,
                              DWORD *second_bytes, DWORD flags);
typedef HRESULT(WINAPI *UNLOCK)(void *self, void *first, DWORD first_bytes, void *second, DWORD second_bytes);
typedef HRESULT(WINAPI *PLAY)(void *self, DWORD reserved, DWORD priority, DWORD flags);
typedef HRESULT(WINAPI *DWORDOUT)(void *self, DWORD *value);
typedef HRESULT(WINAPI *DWORDIN)(void *self, DWORD value);
typedef HRESULT(WINAPI *PLAIN)(void *self);

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT void WINAPI Sleep(DWORD milliseconds);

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

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void caps(const char *name, void *buffer) {
    DWORD value[5];
    HRESULT result;
    value[0] = sizeof value;
    value[2] = 0x5555;
    result = ((CAPS)method(buffer, 3))(buffer, value);
    put(name);
    field("=", result);
    field(" bytes=", value[2]);
    put("\r\n");
}

static void lock(const char *name, void *buffer, DWORD offset, DWORD bytes) {
    void *first = NULL;
    void *second = NULL;
    DWORD first_bytes = 0;
    DWORD second_bytes = 0;
    HRESULT result = ((LOCK)method(buffer, 11))(buffer, offset, bytes, &first, &first_bytes, &second, &second_bytes, 0);
    put(name);
    field("=", result);
    field(" first=", first_bytes);
    field(" second=", second_bytes);
    if (result == 0) {
        field(" unlock=", ((UNLOCK)method(buffer, 19))(buffer, first, first_bytes, second, second_bytes));
    }
    put("\r\n");
}

static DWORD position(void *buffer) {
    DWORD play = 0x5555;
    ((POSITION)method(buffer, 4))(buffer, &play, NULL);
    return play;
}

static void seek(const char *name, void *buffer, DWORD at) {
    HRESULT result = ((DWORDIN)method(buffer, 13))(buffer, at);
    put(name);
    field("=", result);
    field(" at=", position(buffer));
    put("\r\n");
}

static DWORD status(void *buffer) {
    DWORD value = 0x5555;
    ((DWORDOUT)method(buffer, 9))(buffer, &value);
    return value;
}

/* 頭か `from` から一度だけ鳴らし、終わるのを (長くて 4 秒) 待って、終わった後の状態と位置を書く。 */
static void once(const char *name, void *buffer, DWORD from) {
    HRESULT result;
    int i;
    ((DWORDIN)method(buffer, 13))(buffer, from);
    result = ((PLAY)method(buffer, 12))(buffer, 0, 0, 0);
    for (i = 0; i < 200 && (status(buffer) & 1) != 0; i++) {
        Sleep(20);
    }
    put(name);
    field("=", result);
    field(" status=", status(buffer));
    field(" at=", position(buffer));
    put("\r\n");
}

/* ループで鳴らし、見た位置が全てフレームの頭か、全て長さの内かを書く。 */
static void loop(void *buffer, DWORD align, DWORD bytes) {
    HRESULT result;
    DWORD framed = 1;
    DWORD inside = 1;
    DWORD at;
    int i;
    ((DWORDIN)method(buffer, 13))(buffer, 0);
    result = ((PLAY)method(buffer, 12))(buffer, 0, 0, 1);
    for (i = 0; i < 40; i++) {
        at = position(buffer);
        framed &= at % align == 0;
        inside &= at < bytes;
        Sleep(7);
    }
    put("loop");
    field("=", result);
    field(" status=", status(buffer));
    field(" framed=", framed);
    field(" inside=", inside);
    field(" stop=", ((PLAIN)method(buffer, 18))(buffer));
    field(" stopped=", status(buffer));
    put("\r\n");
}

static void sized(void *device, DWORD channels, DWORD bits, DWORD rate, DWORD bytes) {
    WAVEFORMATEX format;
    DWORD desc[9];
    void *buffer = NULL;
    void *copy = NULL;
    HRESULT result;
    int i;
    format.tag = 1;
    format.channels = (WORD)channels;
    format.rate = rate;
    format.align = (WORD)(channels * bits / 8);
    format.bytes_per_second = rate * format.align;
    format.bits = (WORD)bits;
    format.extra = 0;
    for (i = 0; i < 9; i++) {
        desc[i] = 0;
    }
    desc[0] = sizeof desc;
    desc[1] = 0xC0E0;
    desc[2] = bytes;
    desc[4] = (DWORD)&format;
    result = ((CSB)method(device, 3))(device, desc, &buffer, NULL);
    field("channels=", channels);
    field(" bits=", bits);
    field(" bytes=", bytes);
    field(" create=", result);
    put("\r\n");
    if (buffer == NULL) {
        return;
    }
    caps("caps", buffer);
    lock("lock.whole", buffer, 0, bytes);
    lock("lock.one_more", buffer, 0, bytes + 1);
    lock("lock.two_more", buffer, 0, bytes + 2);
    lock("lock.three_more", buffer, 0, bytes + 3);
    lock("lock.last", buffer, bytes - 1, 1);
    lock("lock.last.wrap", buffer, bytes - 1, 8);
    lock("lock.end", buffer, bytes, 1);
    lock("lock.after_end", buffer, bytes + 1, 1);
    lock("lock.odd", buffer, 1, 3);
    seek("seek.1", buffer, 1);
    seek("seek.2", buffer, 2);
    seek("seek.3", buffer, 3);
    seek("seek.5", buffer, 5);
    seek("seek.before_last", buffer, bytes - 2);
    seek("seek.last", buffer, bytes - 1);
    seek("seek.end", buffer, bytes);
    seek("seek.one_more", buffer, bytes + 1);
    seek("seek.two_more", buffer, bytes + 2);
    seek("seek.three_more", buffer, bytes + 3);
    once("once", buffer, 0);
    once("once.odd", buffer, 5);
    once("once.last", buffer, bytes - 1);
    loop(buffer, format.align, bytes);
    result = ((DUP)method(device, 5))(device, buffer, &copy);
    line("duplicate", result);
    if (copy != NULL) {
        caps("duplicate.caps", copy);
        ((PLAIN)method(copy, 2))(copy);
    }
    ((PLAIN)method(buffer, 2))(buffer);
}

static void scenario(const char *name, HWND window) {
    static const DWORD formats[4][2] = {{2, 16}, {1, 16}, {2, 8}, {1, 8}};
    static const DWORD lengths[5] = {804, 805, 806, 807, 808};
    CREATE create = (CREATE)GetProcAddress(LoadLibraryA("dsound.dll"), name);
    void *device = NULL;
    int i;
    int j;
    put(name);
    put("\r\n");
    line("device", create(NULL, &device, NULL));
    if (device == NULL) {
        return;
    }
    line("coop", ((COOP)method(device, 6))(device, window, 3));
    for (i = 0; i < 4; i++) {
        for (j = 0; j < 5; j++) {
            sized(device, formats[i][0], formats[i][1], 8000, lengths[j]);
        }
    }
    sized(device, 2, 16, 44100, 207999);
    ((PLAIN)method(device, 2))(device);
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDsOdd";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDsOdd", "dsodd", WS_POPUP, 100, 100, 160, 120, NULL, NULL, wc.instance, NULL);
    line("window", window != NULL);
    scenario("DirectSoundCreate", window);
    scenario("DirectSoundCreate8", window);
    put("dsodd: exit\r\n");
    ExitProcess(42);
}
