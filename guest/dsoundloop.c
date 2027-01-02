/*
 * 性能の契約の DirectSound のゲスト (dsoundloop): 繰り返し再生する二次バッファへ、frames.txt に書いた回数だけ
 * 位置を読み、一区画を Lock して書き、Unlock する。1 回あたりの確保の回数を、回数の違う二つの実行の差で測る
 * (contracts/allocs.rs)。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *DSCREATE)(const void *guid, void **out, void *outer);
typedef HRESULT(WINAPI *COOP)(void *self, HWND hwnd, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, void *desc, void **out, void *outer);
typedef HRESULT(WINAPI *PLAY)(void *self, DWORD r1, DWORD prio, DWORD flags);
typedef HRESULT(WINAPI *GETPOS)(void *self, DWORD *play, DWORD *write);
typedef HRESULT(WINAPI *LOCKF)(void *self, DWORD off, DWORD bytes, void **p1, DWORD *b1, void **p2, DWORD *b2, DWORD flags);
typedef HRESULT(WINAPI *UNLOCKF)(void *self, void *p1, DWORD b1, void *p2, DWORD b2);

#define BUFFER_BYTES 0x8000u
#define PIECE 0x1000u

/* frames.txt の十進の数。 */
static DWORD frames(void) {
    char text[16];
    DWORD read = 0, count = 0, i;
    HANDLE file = CreateFileA("frames.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE || !ReadFile(file, text, sizeof(text), &read, NULL)) {
        ExitProcess(1);
    }
    CloseHandle(file);
    for (i = 0; i < read && text[i] >= '0' && text[i] <= '9'; i++) {
        count = count * 10 + (DWORD)(text[i] - '0');
    }
    return count;
}

void entry(void) {
    DWORD i, j, count = frames();
    DSCREATE create = (DSCREATE)(void *)GetProcAddress(LoadLibraryA("dsound.dll"), "DirectSoundCreate");
    void *ds = NULL;
    void *buffer = NULL;
    void **vt;
    DWORD desc[5] = {0x14, 0x80000u | 0x8000u, BUFFER_BYTES, 0, 0};
    BYTE format[18] = {1, 0, 2, 0, 0x44, 0xac, 0, 0, 0x10, 0xb1, 2, 0, 4, 0, 16, 0, 0, 0};
    desc[4] = (DWORD)format;
    if (create == NULL || create(NULL, &ds, NULL) != 0) {
        ExitProcess(2);
    }
    ((COOP)(*(void ***)ds)[6])(ds, NULL, 2);
    if (((CSB)(*(void ***)ds)[3])(ds, desc, &buffer, NULL) != 0) {
        ExitProcess(3);
    }
    vt = *(void ***)buffer;
    ((PLAY)vt[12])(buffer, 0, 0, 1);
    for (i = 0; i < count; i++) {
        DWORD play = 0, write = 0, first = 0, second = 0;
        void *one = NULL;
        void *two = NULL;
        ((GETPOS)vt[4])(buffer, &play, &write);
        if (((LOCKF)vt[11])(buffer, (i * PIECE) % BUFFER_BYTES, PIECE, &one, &first, &two, &second, 0) != 0) {
            ExitProcess(4);
        }
        for (j = 0; j < first / 4; j++) {
            ((DWORD *)one)[j] = i;
        }
        ((UNLOCKF)vt[19])(buffer, one, first, two, second);
    }
    ExitProcess(42);
}
