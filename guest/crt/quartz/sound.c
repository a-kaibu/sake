/*
 * 音の描き手: 復号した PCM で DirectSound の一秒の輪のバッファを埋め続け、流れの終わりまで鳴ったら終わりを告げる。
 *
 * 輪の位置と流れのバイトは、再生の位置の進みを足して結びつける。輪の半分より先まで埋めてから待つので、再生の位置が一周する前に必ず見る。
 */

IMPORT HRESULT WINAPI DirectSoundCreate(const GUID *guid, void **device, void *outer);
IMPORT int WINAPI MulDiv(int number, int by, int over);

/* DSBUFFERDESC (DirectX 7 までの大きさ) と WAVEFORMATEX。 */
typedef struct { DWORD size, flags, bytes, reserved; void *format; } BUFFER_DESC;
typedef struct { WORD tag, channels; DWORD rate, average; WORD block, bits, extra; } WAVE;
/* 音量・左右・位置の細かさを使い、前面でなくても鳴るバッファ。 */
#define BUFFER_FLAGS 0x180C0u
#define DSSCL_PRIORITY 2u
#define DSBPLAY_LOOPING 1u

#define DEVICE_BUFFER(device, desc, out) (((HRESULT(WINAPI *)(void *, const BUFFER_DESC *, void **, void *))SLOT(device, 3))(device, desc, out, NULL))
#define DEVICE_LEVEL(device, window, level) (((HRESULT(WINAPI *)(void *, HWND, DWORD))SLOT(device, 6))(device, window, level))
#define BUFFER_CURSOR(buffer, play) (((HRESULT(WINAPI *)(void *, DWORD *, DWORD *))SLOT(buffer, 4))(buffer, play, NULL))
#define BUFFER_LOCK(buffer, at, size, a, an, b, bn) (((HRESULT(WINAPI *)(void *, DWORD, DWORD, void **, DWORD *, void **, DWORD *, DWORD))SLOT(buffer, 11))(buffer, at, size, a, an, b, bn, 0))
#define BUFFER_PLAY(buffer) (((HRESULT(WINAPI *)(void *, DWORD, DWORD, DWORD))SLOT(buffer, 12))(buffer, 0, 0, DSBPLAY_LOOPING))
#define BUFFER_SEEK(buffer, at) (((HRESULT(WINAPI *)(void *, DWORD))SLOT(buffer, 13))(buffer, at))
#define BUFFER_VOLUME(buffer, volume) (((HRESULT(WINAPI *)(void *, LONG))SLOT(buffer, 15))(buffer, volume))
#define BUFFER_PAN(buffer, pan) (((HRESULT(WINAPI *)(void *, LONG))SLOT(buffer, 16))(buffer, pan))
#define BUFFER_STOP(buffer) PLAIN(buffer, 18)
#define BUFFER_UNLOCK(buffer, a, an, b, bn) (((HRESULT(WINAPI *)(void *, void *, DWORD, void *, DWORD))SLOT(buffer, 19))(buffer, a, an, b, bn))

/* 装置と輪のバッファを作る。 */
static BOOL open_sound(MOVIE *movie) {
    SOUND *sound = &movie->sound;
    WAVE wave = {1, (WORD)movie->facts.channels, movie->facts.rate, 0, 0, 16, 0};
    BUFFER_DESC desc = {sizeof desc, BUFFER_FLAGS, 0, 0, NULL};
    wave.block = (WORD)(wave.channels * 2);
    wave.average = wave.rate * wave.block;
    sound->ring = desc.bytes = wave.average;
    desc.format = &wave;
    if (DirectSoundCreate(NULL, &sound->device, NULL) < 0) { return FALSE; }
    if (DEVICE_LEVEL(sound->device, GetDesktopWindow(), DSSCL_PRIORITY) < 0) { return FALSE; }
    if (DEVICE_BUFFER(sound->device, &desc, &sound->buffer) < 0) { return FALSE; }
    sound->fed = CreateEventA(NULL, FALSE, FALSE, NULL);
    sound->kicked = CreateEventA(NULL, FALSE, FALSE, NULL);
    sound->primed = CreateEventA(NULL, TRUE, FALSE, NULL);
    return TRUE;
}
static void close_sound(SOUND *sound) {
    if (sound->buffer != NULL) { RELEASE(sound->buffer); }
    if (sound->device != NULL) { RELEASE(sound->device); }
    if (sound->fed != NULL) { CloseHandle(sound->fed); CloseHandle(sound->kicked); CloseHandle(sound->primed); }
}

/* 再生の位置の進みを流れのバイトに足す。 */
static void follow(SOUND *sound) {
    DWORD at = sound->cursor;
    BUFFER_CURSOR(sound->buffer, &at);
    sound->played += at >= sound->cursor ? at - sound->cursor : at + sound->ring - sound->cursor;
    sound->cursor = at;
}
/* 輪の一続きの所 `out` を、復号した音と、終わりの後の無音で埋める。続きが要るなら FALSE で、埋めた分だけ進む。 */
static BOOL pour(MOVIE *movie, BYTE *out, DWORD size, DWORD *done) {
    SOUND *sound = &movie->sound;
    *done = 0;
    while (*done < size) {
        DWORD written = 0;
        if (sound->ended) {
            volatile BYTE *quiet = out + *done;
            for (; *done < size; ++*done) { *quiet++ = 0; }
            break;
        }
        switch (MpegSound(movie->stream, out + *done, size - *done, &written)) {
        case MADE_ONE: *done += written; break;
        case AT_END: sound->ended = TRUE; sound->total = sound->filled + *done; break;
        case WANTS_MORE: return FALSE;
        }
    }
    return TRUE;
}
/* 輪の空きを埋める。続きが要るなら FALSE。 */
static BOOL fill(MOVIE *movie) {
    SOUND *sound = &movie->sound;
    DWORD room = sound->played + sound->ring - sound->filled, done = 0, more = 0;
    void *a = NULL, *b = NULL;
    DWORD an = 0, bn = 0;
    BOOL whole;
    /* 標本の区切り (4 バイト) に揃える。 */
    room &= ~3u;
    if (room == 0) { return TRUE; }
    if (BUFFER_LOCK(sound->buffer, sound->filled % sound->ring, room, &a, &an, &b, &bn) < 0) { return TRUE; }
    whole = pour(movie, a, an, &done);
    if (whole && bn != 0) {
        sound->filled += done;
        whole = pour(movie, b, bn, &more);
        sound->filled -= done;
    }
    BUFFER_UNLOCK(sound->buffer, a, done, b, more);
    sound->filled += done + more;
    if (done + more != 0) { SetEvent(movie->drained); }
    return whole;
}
/* 次に見るまでのミリ秒: 輪の四分の一か、終わりまで鳴る時間の短い方。 */
static DWORD sound_wait(const SOUND *sound) {
    DWORD left = sound->ended && !sound->told ? sound->total - sound->played : sound->ring;
    if (left > sound->ring / 4) { return 250; }
    return (DWORD)MulDiv((int)left, 1000, (int)sound->ring) + 1;
}
static DWORD WINAPI sound_thread(void *parameter) {
    MOVIE *movie = parameter;
    SOUND *sound = &movie->sound;
    HANDLE ways[3];
    ways[0] = movie->quit;
    ways[1] = sound->kicked;
    ways[2] = sound->fed;
    for (;;) {
        BOOL whole;
        follow(sound);
        whole = fill(movie);
        if (whole) { SetEvent(sound->primed); }
        if (sound->ended && !sound->told && sound->played >= sound->total) {
            sound->told = TRUE;
            renderer_done(movie->graph, &movie->part[PART_SOUND]);
        }
        if (WaitForMultipleObjects(3, ways, FALSE, sound_wait(sound)) == 0) { return 0; }
    }
}
/* 流れの初めに戻す。スレッドの止まっている間に呼ぶ。 */
static void rewind_sound(SOUND *sound) {
    if (sound->buffer == NULL) { return; }
    BUFFER_SEEK(sound->buffer, 0);
    sound->filled = sound->played = sound->cursor = sound->total = 0;
    sound->ended = sound->told = FALSE;
    ResetEvent(sound->primed);
}
