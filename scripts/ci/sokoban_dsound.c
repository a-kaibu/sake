/* 各面のクリア音を DirectSound の二次バッファで一度だけ鳴らす。 */
#include "sokoban_board.h"
#include "winmm.h"

enum { DSSCL_NORMAL = 1, DSBSTATUS_PLAYING = 1, PCM_BYTES = SAMPLES * sizeof(short) };

typedef struct {
    DWORD size, flags, bytes, reserved;
    const WAVEFORMATEX *format;
} DSBUFFERDESC;

/* guest/dsound.c と同じ IDirectSound、IDirectSoundBuffer のスロット。 */
typedef struct Sound Sound;
typedef struct Buffer Buffer;
struct Sound {
    const struct {
        void *slots_0_1[2];
        DWORD (WINAPI *release)(Sound *);
        LONG (WINAPI *create_buffer)(Sound *, const DSBUFFERDESC *, Buffer **, void *);
        void *slot_4;
        LONG (WINAPI *duplicate)(Sound *, Buffer *, Buffer **);
        LONG (WINAPI *set_cooperative_level)(Sound *, HWND, DWORD);
    } *vtbl;
};
struct Buffer {
    const struct {
        void *slots_0_1[2];
        DWORD (WINAPI *release)(Buffer *);
        void *slots_3_8[6];
        LONG (WINAPI *get_status)(Buffer *, DWORD *);
        void *slot_10;
        LONG (WINAPI *lock)(Buffer *, DWORD, DWORD, void **, DWORD *, void **, DWORD *, DWORD);
        LONG (WINAPI *play)(Buffer *, DWORD, DWORD, DWORD);
        void *slots_13_18[6];
        LONG (WINAPI *unlock)(Buffer *, void *, DWORD, void *, DWORD);
    } *vtbl;
};

IMPORT LONG WINAPI DirectSoundCreate(const void *, Sound **, void *);
IMPORT void WINAPI Sleep(DWORD millis);

static DWORD fill(Buffer *buffer, const short *pcm) {
    void *first, *second;
    DWORD bytes, tail;
    if (buffer->vtbl->lock(buffer, 0, PCM_BYTES, &first, &bytes, &second, &tail, 0)) return 123;
    /* 先頭から全長を取るので、末尾で折り返さない。 */
    BOOL contiguous = first && bytes == PCM_BYTES && !tail;
    if (contiguous) {
        for (int i = 0; i < SAMPLES; i++) ((short *)first)[i] = pcm[i];
    }
    if (buffer->vtbl->unlock(buffer, first, bytes, second, tail) || !contiguous) return 124;
    return 0;
}

static DWORD play_once(Buffer *buffer, Buffer *original) {
    if (buffer->vtbl->play(buffer, 0, 0, 0)) return 125;
    if (original) {
        /* 次の 10 ms の出力より前に、複製先が消費済みの先頭 4 ms を元から書き換える。 */
        void *first, *second;
        DWORD bytes, tail;
        enum { PREFIX = 32 * sizeof(short) };
        Sleep(5);
        if (original->vtbl->lock(original, 0, PREFIX, &first, &bytes, &second, &tail, 0)) return 131;
        BOOL contiguous = first && bytes == PREFIX && !tail;
        if (contiguous) {
            for (int i = 0; i < 32; i++) ((short *)first)[i] = 0;
        }
        if (original->vtbl->unlock(original, first, bytes, second, tail) || !contiguous) return 132;
    }
    /* 自然終了では停止通知が来ないので、最長 2 秒まで再生状態を確かめる。 */
    for (int elapsed = 0; elapsed < 2000; elapsed += 10) {
        DWORD status;
        Sleep(10);
        if (buffer->vtbl->get_status(buffer, &status)) return 126;
        if (!(status & DSBSTATUS_PLAYING)) return 0;
    }
    return 127;
}

void board_chime(HWND window, const short *pcm) {
    static const WAVEFORMATEX format = {WAVE_FORMAT_PCM, 1, 8000, 16000, 2, 16, 0};
    static const DSBUFFERDESC desc = {sizeof desc, 0, PCM_BYTES, 0, &format};
    Sound *sound = NULL;
    Buffer *buffer = NULL;
    if (DirectSoundCreate(NULL, &sound, NULL) || !sound) ExitProcess(120);
    DWORD error;
    if (sound->vtbl->set_cooperative_level(sound, window, DSSCL_NORMAL)) {
        error = 121;
    } else if (sound->vtbl->create_buffer(sound, &desc, &buffer, NULL) || !buffer) {
        error = 122;
    } else {
        static int stage;
        Buffer *copy = NULL;
        /* 2 面だけ複製後に書き込む。独立したデータを持つ実装なら確認音が一致しない。 */
        if (++stage == 2 && (sound->vtbl->duplicate(sound, buffer, &copy) || !copy)) {
            error = 130;
        } else {
            error = fill(buffer, pcm);
            if (!error) error = copy ? play_once(copy, buffer) : play_once(buffer, NULL);
            if (copy && copy->vtbl->release(copy) && !error) error = 133;
        }
        if (buffer->vtbl->release(buffer) && !error) error = 128;
    }
    if (sound->vtbl->release(sound) && !error) error = 129;
    if (error) ExitProcess(error);
}
