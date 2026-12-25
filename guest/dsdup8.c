/*
 * IDirectSound8::DuplicateSoundBuffer の測定 (体験版 e155、NeXAS): 複製が継ぐ値 (音量・パン・周波数・位置・状態・形式・GetCaps)、
 * 中身を元と共有するか、IDirectSoundBuffer8 の照会、元を手放した後の複製、複製の複製。DirectSoundCreate の装置と並べる。
 *
 * 番地は書かず、同じかだけを書く。音は鳴らさない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

static const GUID IID_DSB8 = {0x6825a449, 0x7524, 0x4d82, {0x92, 0x0f, 0x50, 0xe3, 0x6a, 0xb3, 0xab, 0x1e}};

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *CALL0)(void *self);
typedef HRESULT(WINAPI *CALL1)(void *self, DWORD a);
typedef HRESULT(WINAPI *CALL2)(void *self, DWORD a, DWORD b);
typedef HRESULT(WINAPI *CALL3)(void *self, DWORD a, DWORD b, DWORD c);
typedef HRESULT(WINAPI *CALL4)(void *self, DWORD a, DWORD b, DWORD c, DWORD d);
typedef HRESULT(WINAPI *CALL7)(void *self, DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f, DWORD g);
#define SLOT(type, object, index) ((type)(*(void ***)(object))[index])

#define BYTES 0x100u

static void release(const char *name, void *object) {
    line(name, (DWORD)SLOT(CALL0, object, 2)(object));
}

/* バッファの値を全て書く。 */
static void values(const char *name, void *buffer) {
    DWORD caps[5] = {20, 0, 0, 0, 0};
    DWORD value = 0xAAAAAAAAu, other = 0xAAAAAAAAu;
    WORD wfx[9];
    DWORD i;
    put(name);
    put("\r\n");
    line(" caps", (DWORD)SLOT(CALL1, buffer, 3)(buffer, (DWORD)caps));
    line(" caps.flags", caps[1]);
    line(" caps.bytes", caps[2]);
    line(" volume", (DWORD)SLOT(CALL1, buffer, 6)(buffer, (DWORD)&value));
    line(" volume.value", value);
    line(" pan", (DWORD)SLOT(CALL1, buffer, 7)(buffer, (DWORD)&value));
    line(" pan.value", value);
    line(" frequency", (DWORD)SLOT(CALL1, buffer, 8)(buffer, (DWORD)&value));
    line(" frequency.value", value);
    line(" status", (DWORD)SLOT(CALL1, buffer, 9)(buffer, (DWORD)&value));
    line(" status.value", value);
    line(" position", (DWORD)SLOT(CALL2, buffer, 4)(buffer, (DWORD)&value, (DWORD)&other));
    line(" position.play", value);
    for (i = 0; i < 9; i++) {
        wfx[i] = 0xAAAA;
    }
    line(" format", (DWORD)SLOT(CALL3, buffer, 5)(buffer, (DWORD)wfx, 18, (DWORD)&value));
    line(" format.written", value);
    line(" format.rate", wfx[2]);
    line(" format.bits", wfx[7]);
}

/* 全体を錠し、書くなら `seed` から始まる並びを書いて、一つめと最後のバイトを書き出す。 */
static void bytes(const char *name, void *buffer, DWORD seed) {
    BYTE *data = NULL;
    DWORD length = 0;
    DWORD i;
    line(name, (DWORD)SLOT(CALL7, buffer, 11)(buffer, 0, BYTES, (DWORD)&data, (DWORD)&length, 0, 0, 0));
    if (data == NULL) {
        return;
    }
    if (seed != 0) {
        for (i = 0; i < length; i++) {
            data[i] = (BYTE)(seed + i);
        }
    }
    line(" first", data[0]);
    line(" last", data[length - 1]);
    SLOT(CALL4, buffer, 19)(buffer, (DWORD)data, length, 0, 0);
}

static void *copy_of(const char *name, void *ds, void *buffer) {
    void *copy = (void *)0xAAAAAAAAu;
    SetLastError(1234);
    line(name, (DWORD)SLOT(CALL2, ds, 5)(ds, (DWORD)buffer, (DWORD)&copy));
    line(" error", GetLastError());
    if (copy == (void *)0xAAAAAAAAu || copy == NULL) {
        line(" none", (DWORD)copy);
        return NULL;
    }
    line(" same", copy == buffer);
    return copy;
}

static void buffer8(const char *name, void *buffer) {
    void *found = NULL;
    line(name, (DWORD)SLOT(CALL2, buffer, 0)(buffer, (DWORD)&IID_DSB8, (DWORD)&found));
    if (found != NULL) {
        line(" same", found == buffer);
        release(" release", found);
    }
}

static void sound(void *ds, DWORD size, DWORD flags) {
    static WORD wfx[9] = {1, 1, 0x5622, 0, 0x5622, 0, 1, 8, 0};
    DWORD desc[9] = {0, 0, BYTES, 0, 0, 0, 0, 0, 0};
    void *buffer = NULL;
    void *copy;
    void *again;
    desc[0] = size;
    desc[1] = flags;
    desc[4] = (DWORD)wfx;
    line("flags", flags);
    line("buffer", (DWORD)SLOT(CALL3, ds, 3)(ds, (DWORD)desc, (DWORD)&buffer, 0));
    if (buffer == NULL) {
        return;
    }
    /* 範囲の外の値と、読む先の NULL (制御の旗の無いときにどちらの誤りが先か)。 */
    line("bad.volume", (DWORD)SLOT(CALL1, buffer, 15)(buffer, 1));
    line("bad.pan", (DWORD)SLOT(CALL1, buffer, 16)(buffer, 20000));
    line("bad.frequency", (DWORD)SLOT(CALL1, buffer, 17)(buffer, 1));
    line("null.volume", (DWORD)SLOT(CALL1, buffer, 6)(buffer, 0));
    line("null.pan", (DWORD)SLOT(CALL1, buffer, 7)(buffer, 0));
    line("null.frequency", (DWORD)SLOT(CALL1, buffer, 8)(buffer, 0));
    line("set.volume", (DWORD)SLOT(CALL1, buffer, 15)(buffer, (DWORD)-600));
    line("set.pan", (DWORD)SLOT(CALL1, buffer, 16)(buffer, 300));
    line("set.frequency", (DWORD)SLOT(CALL1, buffer, 17)(buffer, 11025));
    line("set.position", (DWORD)SLOT(CALL1, buffer, 13)(buffer, 0x40));
    bytes("source.write", buffer, 0x11);
    values("source", buffer);
    copy = copy_of("duplicate", ds, buffer);
    if (copy != NULL) {
        values("copy", copy);
        bytes("copy.read", copy, 0);
        bytes("copy.write", copy, 0x31);
        bytes("source.read", buffer, 0);
        buffer8("copy.buffer8", copy);
        buffer8("source.buffer8", buffer);
        line("copy.volume", (DWORD)SLOT(CALL1, copy, 15)(copy, (DWORD)-1000));
        line("copy.position", (DWORD)SLOT(CALL1, copy, 13)(copy, 0x20));
        values("source.after", buffer);
        release("source.release", buffer);
        bytes("copy.alone", copy, 0);
        again = copy_of("duplicate.again", ds, copy);
        if (again != NULL) {
            values("again", again);
            bytes("again.read", again, 0);
            release("again.release", again);
        }
        values("copy.after", copy);
        release("copy.release", copy);
    } else {
        release("source.release", buffer);
    }
}

static void device(const char *entry_name) {
    static WNDCLASSA wc;
    HANDLE dll = LoadLibraryA("dsound.dll");
    HRESULT(WINAPI *create)(const void *, void **, void *) = (HRESULT(WINAPI *)(const void *, void **, void *))GetProcAddress(dll, entry_name);
    HWND window;
    void *ds = NULL;
    put(entry_name);
    put("\r\n");
    line("create", (DWORD)create(NULL, &ds, NULL));
    if (ds == NULL) {
        return;
    }
    wc.proc = DefWindowProcA;
    wc.instance = GetModuleHandleA(NULL);
    wc.class_name = "SakeDsDup8";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDsDup8", "SakeDsDup8", 0x80000000u, 0, 0, 0x40, 0x40, NULL, NULL, wc.instance, NULL);
    line("coop", (DWORD)SLOT(CALL2, ds, 6)(ds, (DWORD)window, 2));
    /* CTRLFREQUENCY | CTRLPAN | CTRLVOLUME と、LOCSOFTWARE・GLOBALFOCUS・GETCURRENTPOSITION2 を足したもの、制御の無いもの。 */
    sound(ds, 36, 0xE0);
    sound(ds, 20, 0x180E8);
    sound(ds, 36, 0);
    line("duplicate.null", (DWORD)SLOT(CALL2, ds, 5)(ds, 0, (DWORD)&dll));
    release("release", ds);
    DestroyWindow(window);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dsdup8: start\r\n");
    device("DirectSoundCreate8");
    device("DirectSoundCreate");
    put("dsdup8: end\r\n");
    ExitProcess(42);
}
