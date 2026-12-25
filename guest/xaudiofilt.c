/*
 * XAudio2 (2.9) の SetFilterParameters・SetOutputFilterParameters で頼んだフィルタが、GetFilterParameters・GetOutputFilterParameters から見えるのは
 * いつかを確かめるゲスト。声の様子 (作ったまま・鳴っている・尽きている・止めた) と、混ぜる声と、止めたエンジンごとに書く。
 */
#include "xaudio.h"

IMPORT LONG WINAPI XAudio2Create(void **out, UINT flags, UINT processor);

static BYTE pcm[8192];

/* 頼んだ周波数の比。 */
static DWORD asked = 0x3F000000;

static void put_filter(const char *name, Object *voice, Object *to) {
    FILTER now = {0x55, 0, 0};
    if (to == NULL) {
        CALL(voice, 9, F1)(voice, (DWORD)&now);
    } else {
        CALL(voice, 11, F2)(voice, (DWORD)to, (DWORD)&now);
    }
    put(name);
    put("=");
    put_hex(now.kind);
    put(",");
    put_hex(bits_of(now.frequency));
}

/* フィルタを頼んで、直後と、拍の後の値を書く。 */
static void look(const char *name, Object *voice, Object *to) {
    FILTER filter = {1, 0, 1.25f};
    union { DWORD bits; float number; } both;
    LONG got;
    asked += 0x10000;
    both.bits = asked;
    filter.frequency = both.number;
    got = to == NULL ? CALL(voice, 8, F2)(voice, (DWORD)&filter, 0) : CALL(voice, 10, F3)(voice, (DWORD)to, (DWORD)&filter, 0);
    put(name);
    put(to == NULL ? "" : ".send");
    value(" set", (DWORD)got);
    value(" to", asked);
    put_filter(" now", voice, to);
    Sleep(60);
    put_filter(" later", voice, to);
    put("\r\n");
}

static Object *source(UINT flags, const SENDS *sends) {
    Object *voice = NULL;
    static const WAVE wave = {1, 2, 48000, 192000, 4, 16, 0};
    CALL(engine, 5, F7)(engine, (DWORD)&voice, (DWORD)&wave, flags, 0x40000000, 0, (DWORD)sends, 0);
    return voice;
}
static void submit(Object *voice, UINT bytes, UINT loops) {
    BUFFER buffer = {0, bytes, pcm, 0, 0, 0, 0, loops, NULL};
    CALL(voice, 21, F2)(voice, (DWORD)&buffer, 0);
}
static void both(const char *name, Object *voice) {
    look(name, voice, NULL);
    look(name, voice, master);
}

void entry(void) {
    SEND send = {0x80, NULL};
    SENDS sends = {1, &send};
    Object *voice;
    Object *mix = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudiofilt: start\r\n");
    CoInitialize(NULL);
    XAudio2Create((void **)&engine, 0, 1);
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, 0, 6);
    send.voice = master;
    voice = source(8, &sends);
    both("made", voice);
    submit(voice, 8000, 255);
    both("queued", voice);
    CALL(voice, 19, F2)(voice, 0, 0);
    Sleep(60);
    put_filter("started", voice, NULL);
    put_filter(" send", voice, master);
    put("\r\n");
    both("playing", voice);
    CALL(voice, 20, F2)(voice, 0, 0);
    Sleep(60);
    both("stopped", voice);
    CALL(voice, 22, F0)(voice);
    CALL(voice, 19, F2)(voice, 0, 0);
    Sleep(60);
    put_filter("emptied", voice, NULL);
    put_filter(" send", voice, master);
    put("\r\n");
    both("empty", voice);
    submit(voice, 400, 0);
    Sleep(60);
    both("starved", voice);
    submit(voice, 8000, 255);
    Sleep(60);
    CALL(engine, 9, F0)(engine);
    both("halted", voice);
    CALL(engine, 8, F0)(engine);
    Sleep(60);
    put_filter("resumed", voice, NULL);
    put_filter(" send", voice, master);
    put("\r\n");
    CALL(voice, 18, F0)(voice);
    CALL(engine, 6, F7)(engine, (DWORD)&mix, 2, 48000, 8, 0, (DWORD)&sends, 0);
    both("submix", mix);
    voice = source(0, NULL);
    send.flags = 0;
    send.voice = mix;
    CALL(voice, 1, F1)(voice, (DWORD)&sends);
    both("submix.linked", mix);
    submit(voice, 8000, 255);
    CALL(voice, 19, F2)(voice, 0, 0);
    Sleep(60);
    both("submix.fed", mix);
    CALL(voice, 20, F2)(voice, 0, 0);
    Sleep(60);
    both("submix.unfed", mix);
    CALL(voice, 18, F0)(voice);
    CALL(engine, 9, F0)(engine);
    both("submix.halted", mix);
    CALL(mix, 18, F0)(mix);
    CALL(master, 18, F0)(master);
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    put("xaudiofilt: end\r\n");
    ExitProcess(42);
}
