/*
 * XAudio2 の拍の知らせを覚えて書く、guest/xaudiocb.c・xaudiogap.c・xaudioend.c の共通の部分。
 *
 * 声とバッファを動かす手順は、エンジンの拍の始めの知らせの中で行うので、鳴らすスレッドと呼ぶスレッドの速さによらない。書く行は拍を E で始め F で
 * 終え、声の知らせは P (拍の始め、必要なバイト数)・b (バッファの始め)・l (繰り返し)・e (バッファの終わり)・S (流れの終わり)・Q (拍の終わり) に声の
 * 番号を付ける。括弧の中は、その時の GetState の待つバッファの数と消費した標本の数。
 */
#ifndef SAKE_GUEST_XAUDIOPASS_H
#define SAKE_GUEST_XAUDIOPASS_H

#include "xaudio.h"

IMPORT LONG WINAPI XAudio2Create(void **out, UINT flags, UINT processor);
IMPORT DWORD WINAPI GetCurrentThreadId(void);

#define VOICES 3
#define ROOM 1200
static BYTE pcm[65536];
static Object *voices[VOICES];
static struct { char kind, voice, stated; DWORD value; DWORD queued, played; } events[ROOM];
static volatile DWORD event_count;
static volatile DWORD left;
static volatile DWORD step;
static volatile DWORD opened;
static volatile DWORD threads_differ;
static DWORD sound_thread;
static void (*volatile act)(DWORD);
static void (*volatile on_event)(char, DWORD, DWORD);

/* 知らせの中から、待つスレッドに行わせる操作。 */
static void (*volatile asked)(void);
/* 待つスレッドが頼まれた操作を行いながら待つ。 */
static inline void wait_asked(void) {
    DWORD i;
    for (i = 0; i < 5000 && left != 0; i++) {
        void (*now)(void) = asked;
        if (now != NULL) {
            now();
            asked = NULL;
        }
        Sleep(1);
    }
}
/* 知らせの中で、待つスレッドが操作を終えるまで待つ (音のスレッドを待って戻らなければ 300 ミリ秒で諦める)。 */
static inline DWORD across(void (*what)(void)) {
    DWORD i;
    asked = what;
    for (i = 0; i < 300 && asked != NULL; i++) {
        Sleep(1);
    }
    return asked == NULL;
}

static void note(char kind, DWORD voice, DWORD value, int stated) {
    if (left != 0 && event_count < ROOM) {
        DWORD at = event_count;
        events[at].kind = kind;
        events[at].voice = (char)voice;
        events[at].value = value;
        events[at].stated = (char)stated;
        if (stated) {
            STATE state;
            CALL(voices[voice], 25, F2)(voices[voice], (DWORD)&state, 0);
            events[at].queued = state.queued;
            events[at].played = (DWORD)state.played;
        }
        event_count = at + 1;
    }
    if (sound_thread == 0) {
        sound_thread = GetCurrentThreadId();
    }
    threads_differ |= sound_thread != GetCurrentThreadId();
    if (left != 0 && on_event != NULL) {
        on_event(kind, voice, value);
    }
}

#define CALLBACKS(n) \
    static void WINAPI pass_start##n(void *self, UINT bytes) { (void)self; note('P', n, bytes, 1); } \
    static void WINAPI pass_end##n(void *self) { (void)self; note('Q', n, 0, 0); } \
    static void WINAPI stream_end##n(void *self) { (void)self; note('S', n, 0, 1); } \
    static void WINAPI buffer_start##n(void *self, void *context) { (void)self; note('b', n, (DWORD)context, 1); } \
    static void WINAPI buffer_end##n(void *self, void *context) { (void)self; note('e', n, (DWORD)context, 1); } \
    static void WINAPI loop_end##n(void *self, void *context) { (void)self; note('l', n, (DWORD)context, 1); } \
    static void WINAPI voice_error##n(void *self, void *context, LONG error) { (void)self; (void)error; note('x', n, (DWORD)context, 0); }
#define TABLE(n) {(void *)pass_start##n, (void *)pass_end##n, (void *)stream_end##n, (void *)buffer_start##n, (void *)buffer_end##n, (void *)loop_end##n, (void *)voice_error##n}
CALLBACKS(0)
CALLBACKS(1)
CALLBACKS(2)
static void *const tables[VOICES][7] = {TABLE(0), TABLE(1), TABLE(2)};
static Object callbacks[VOICES] = {{tables[0]}, {tables[1]}, {tables[2]}};

static void WINAPI engine_start(void *self) {
    (void)self;
    if (left != 0) {
        note('E', 0, 0, 0);
        if (act != NULL) {
            act(step);
        }
        step++;
        opened = 1;
    }
}
/* 頼んだ時に既に進んでいた拍の終わりは書かない。 */
static void WINAPI engine_end(void *self) {
    (void)self;
    if (left != 0 && opened) {
        opened = 0;
        note('F', 0, 0, 0);
        left--;
    }
}
static void WINAPI engine_error(void *self, LONG error) {
    (void)self;
    (void)error;
}
static void *const engine_table[] = {(void *)engine_start, (void *)engine_end, (void *)engine_error};
static Object engine_callback = {engine_table};

static inline LONG submit(DWORD voice, UINT flags, UINT bytes, UINT begin, UINT length, UINT loop_begin, UINT loop_length, UINT loops, DWORD context) {
    BUFFER buffer;
    buffer.flags = flags;
    buffer.bytes = bytes;
    buffer.data = pcm;
    buffer.begin = begin;
    buffer.length = length;
    buffer.loop_begin = loop_begin;
    buffer.loop_length = loop_length;
    buffer.loops = loops;
    buffer.context = (void *)context;
    return CALL(voices[voice], 21, F2)(voices[voice], (DWORD)&buffer, 0);
}

static inline void put_plain(DWORD number) {
    char digits[12];
    int at = 11;
    digits[at] = 0;
    do {
        digits[--at] = (char)('0' + number % 10);
        number /= 10;
    } while (number != 0);
    put(digits + at);
}

static inline LONG make_with(DWORD voice, WORD channels, DWORD rate, WORD bits, UINT flags, const void *sends) {
    WAVE wave;
    wave.tag = bits == 32 ? 3 : 1;
    wave.channels = channels;
    wave.rate = rate;
    wave.align = (WORD)(channels * bits / 8);
    wave.average = rate * wave.align;
    wave.bits = bits;
    wave.extra = 0;
    return CALL(engine, 5, F7)(engine, (DWORD)&voices[voice], (DWORD)&wave, flags, 0x41000000, (DWORD)&callbacks[voice], (DWORD)sends, 0);
}
static inline void make(DWORD voice, WORD channels, DWORD rate, WORD bits) { make_with(voice, channels, rate, bits, 0, NULL); }

/* 手順 steps を passes 拍の間行い、知らせを書いて、声を全て壊す。 */
static inline void run(const char *name, void (*steps)(DWORD), void (*seen)(char, DWORD, DWORD), DWORD passes) {
    DWORD i;
    event_count = 0;
    step = 0;
    opened = 0;
    act = steps;
    on_event = seen;
    left = passes;
    wait_asked();
    put("== ");
    put(name);
    put("\r\n");
    for (i = 0; i < event_count; i++) {
        char mark[3];
        mark[0] = events[i].kind;
        mark[1] = events[i].kind == 'E' || events[i].kind == 'F' ? 0 : (char)('0' + events[i].voice);
        mark[2] = 0;
        put(mark);
        if (events[i].kind == 'P' || events[i].kind == 'b' || events[i].kind == 'e' || events[i].kind == 'l' || events[i].kind == 'r') {
            put(":");
            put_plain(events[i].value);
        }
        if (events[i].stated) {
            put("(");
            put_plain(events[i].queued);
            put(",");
            put_plain(events[i].played);
            put(")");
        }
        put(events[i].kind == 'F' ? "\r\n" : " ");
    }
    for (i = 0; i < VOICES; i++) {
        if (voices[i] != NULL) {
            CALL(voices[i], 18, F0)(voices[i]);
            voices[i] = NULL;
        }
    }
}

static inline LONG start(DWORD voice) { return CALL(voices[voice], 19, F2)(voices[voice], 0, 0); }
static inline LONG stop(DWORD voice, DWORD flags) { return CALL(voices[voice], 20, F2)(voices[voice], flags, 0); }
static inline LONG flush(DWORD voice) { return CALL(voices[voice], 22, F0)(voices[voice]); }
static inline LONG ratio(DWORD voice, float to) { return CALL(voices[voice], 26, F2)(voices[voice], bits_of(to), 0); }
static inline void result(LONG got) { note('r', 9, (DWORD)got & 0xFFFF, 0); }
static inline void look(DWORD voice) { note('s', voice, 0, 1); }

#endif
