/*
 * XAudio2 (2.9) で混ぜる音の場面。guest/xaudiomix.c (Windows で混ぜた後の標本を取り出す) と guest/xaudiotone.c (sake がホストへ渡す音を比べる) が
 * 同じ場面を鳴らす。操作はエンジンの拍の始めの知らせの中で行うので、鳴らすスレッドと呼ぶスレッドの速さによらない。
 */
#ifndef SAKE_GUEST_XAUDIOMIX_H
#define SAKE_GUEST_XAUDIOMIX_H

#include "xaudio.h"

IMPORT LONG WINAPI XAudio2Create(void **out, UINT flags, UINT processor);

/* 音の種類: 左 0.5 と右 0.25 の続く音か、乱数。 */
#define FLAT 0
#define NOISE 1
#define SAMPLES 16000

static BYTE pcm[SAMPLES * 8];
static Object *voices[3];
/* mix の後ろに置く 2 段目の混ぜる声。 */
static Object *second;
/* mix と同じ段の混ぜる声。 */
static Object *beside;
static Object *mix;
static volatile DWORD left;
static volatile DWORD step;
static volatile DWORD opened;
static void (*volatile act)(DWORD);

/* 形式 bits (32 は単精度、33 は整数) の標本で pcm を満たす。 */
static inline void fill(int kind, WORD channels, DWORD bits) {
    DWORD state = 12345;
    DWORD i;
    WORD k;
    BYTE *to = pcm;
    for (i = 0; i < SAMPLES; i++) {
        for (k = 0; k < channels; k++) {
            DWORD word;
            int byte;
            int width = bits == 33 ? 4 : (int)bits / 8;
            state = state * 1103515245u + 12345u;
            word = kind == FLAT ? 0x40000000u >> k : state;
            if (bits == 32) {
                word = bits_of((float)(int)word / 2147483648.0f);
            }
            if (bits == 8) {
                word ^= 0x80000000u;
            }
            for (byte = 0; byte < width; byte++) {
                *to++ = (BYTE)(word >> (8 * (4 - width + byte)));
            }
        }
    }
}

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
static volatile DWORD crossed;
/* 声 0 の知らせの中で行う操作 (拍の始め P、終わり Q、バッファの始め b)。 */
static void (*volatile told)(char, DWORD);
static void WINAPI voice_start(void *self, UINT bytes) { (void)self; (void)bytes; if (told != NULL && left != 0 && opened) { told('P', step - 1); } }
static void WINAPI voice_end(void *self) { (void)self; if (told != NULL && left != 0 && opened) { told('Q', step - 1); } }
static void WINAPI voice_quiet(void *self) { (void)self; }
static void WINAPI voice_word(void *self, void *context) { (void)self; (void)context; }
static void WINAPI voice_begun(void *self, void *context) { (void)self; (void)context; if (told != NULL && left != 0 && opened) { told('b', step - 1); } }
static void WINAPI voice_error(void *self, void *context, LONG error) { (void)self; (void)context; (void)error; }
static void *const loud_table[] = {(void *)voice_start, (void *)voice_end, (void *)voice_quiet, (void *)voice_begun, (void *)voice_word, (void *)voice_word, (void *)voice_error};
static void *const quiet_table[] = {(void *)voice_word, (void *)voice_quiet, (void *)voice_quiet, (void *)voice_word, (void *)voice_word, (void *)voice_word, (void *)voice_error};
static Object voice_callbacks[3] = {{loud_table}, {quiet_table}, {quiet_table}};

static inline void make(DWORD at, WORD channels, DWORD rate, DWORD bits, const SENDS *sends) {
    WAVE wave;
    wave.tag = bits == 32 ? 3 : 1;
    wave.channels = channels;
    wave.rate = rate;
    wave.bits = (WORD)(bits == 33 ? 32 : bits);
    wave.align = (WORD)(channels * wave.bits / 8);
    wave.average = rate * wave.align;
    wave.extra = 0;
    CALL(engine, 5, F7)(engine, (DWORD)&voices[at], (DWORD)&wave, 0, 0x40000000, (DWORD)&voice_callbacks[at], (DWORD)sends, 0);
}
static inline void submit_loops(DWORD at, UINT bytes, UINT loops) {
    BUFFER buffer;
    buffer.flags = 0;
    buffer.bytes = bytes;
    buffer.data = pcm;
    buffer.begin = buffer.length = buffer.loop_begin = buffer.loop_length = 0;
    buffer.loops = loops;
    buffer.context = NULL;
    CALL(voices[at], 21, F2)(voices[at], (DWORD)&buffer, 0);
}
static inline void submit(DWORD at, UINT bytes) { submit_loops(at, bytes, 0); }
static inline void start(DWORD at) { CALL(voices[at], 19, F2)(voices[at], 0, 0); }
static inline void loud(Object *voice, float to) { CALL(voice, 12, F2)(voice, bits_of(to), 0); }
static inline void sides(Object *voice, float one, float two) {
    float levels[2];
    levels[0] = one;
    levels[1] = two;
    CALL(voice, 14, F3)(voice, 2, (DWORD)levels, 0);
}
static inline void matrix(Object *voice, Object *to, float a, float b, float c, float d) {
    float levels[4];
    levels[0] = a;
    levels[1] = b;
    levels[2] = c;
    levels[3] = d;
    CALL(voice, 16, F5)(voice, (DWORD)to, 2, 2, (DWORD)levels, 0);
}
/* voice を、混ぜる声と、頼めば主の声へも送る。 */
static inline void through(DWORD at, int kind, DWORD bits, UINT count) {
    SEND sends[2];
    SENDS list;
    sends[0].flags = sends[1].flags = 0;
    if (mix == NULL) {
        CALL(engine, 6, F7)(engine, (DWORD)&mix, 2, 48000, 0, 0, 0, 0);
    }
    sends[0].voice = mix;
    sends[1].voice = master;
    list.count = count;
    list.sends = sends;
    fill(kind, 2, bits);
    make(at, 2, 48000, bits, &list);
}

static inline void noise(WORD channels, DWORD bits) {
    fill(NOISE, channels, bits);
    make(0, channels, 48000, bits, NULL);
}
static inline void flat_at(DWORD rate) {
    fill(FLAT, 2, 16);
    make(0, 2, rate, 16, NULL);
}
static inline void begin(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 15000);
        start(0);
    }
}

static inline void noise_made(void) { noise(2, 16); }
static inline void mono_made(void) { noise(1, 16); }
static inline void bytes_made(void) { noise(2, 8); }
static inline void packed_made(void) { noise(2, 24); }
static inline void whole_made(void) { noise(2, 33); }
static inline void float_made(void) { noise(2, 32); }
static inline void half_made(void) { noise(2, 16); loud(voices[0], 0.5f); }
static inline void third_made(void) { noise(2, 16); loud(voices[0], 0.333f); }
static inline void loud_made(void) { noise(2, 16); loud(voices[0], 4); }
static inline void turned_made(void) { noise(2, 16); loud(voices[0], -0.7f); }
static inline void sides_made(void) { noise(2, 16); loud(voices[0], 0.3f); sides(voices[0], 0.5f, 0.25f); }
static inline void matrix_made(void) { noise(2, 16); matrix(voices[0], master, 0.1f, 0.2f, 0.3f, 0.4f); }
static inline void submix_made(void) {
    through(0, NOISE, 16, 1);
    loud(voices[0], 0.7f);
    loud(mix, 0.6f);
    sides(mix, 0.9f, 0.8f);
    matrix(mix, master, 0.5f, 0.25f, 0.125f, 1);
    loud(master, 0.3f);
}
static inline void two_made(void) {
    through(0, NOISE, 16, 2);
    make(1, 2, 48000, 16, NULL);
    loud(voices[0], 0.7f);
    loud(voices[1], 0.9f);
    loud(mix, 0.6f);
    matrix(voices[0], mix, 0.1f, 0.2f, 0.3f, 0.4f);
    matrix(voices[0], master, 0.4f, 0.3f, 0.2f, 0.1f);
}
static inline void two_steps(DWORD at) {
    begin(at);
    if (at == 1) {
        submit(1, 4 * 5000);
        start(1);
    }
}

static inline void flat_made(void) { flat_at(48000); }
static inline void low_made(void) { flat_at(48000); loud(voices[0], 0.25f); }
static inline void flat_mix_made(void) { through(0, FLAT, 16, 1); }
static inline void slow_made(void) { flat_at(24000); }
static inline void deep_made(void) {
    flat_at(48000);
    CALL(voices[0], 26, F2)(voices[0], 0x3F000000, 0);
}
static inline void rate_44100_made(void) { flat_at(44100); }
static inline void rate_96000_made(void) { flat_at(96000); }
static inline void rate_1000_made(void) { flat_at(1000); }
static inline void rate_8000_made(void) { flat_at(8000); }
static inline void rate_22100_made(void) { flat_at(22100); }
static inline void rate_44250_made(void) { flat_at(44250); }
static inline void rate_200000_made(void) { flat_at(200000); }

static inline void down_steps(DWORD at) { begin(at); if (at == 3) { loud(voices[0], 0.25f); } }
static inline void up_steps(DWORD at) { begin(at); if (at == 3) { loud(voices[0], 1); } }
static inline void sides_steps(DWORD at) { begin(at); if (at == 3) { sides(voices[0], 0.5f, 0.125f); } }
static inline void matrix_steps(DWORD at) { begin(at); if (at == 3) { matrix(voices[0], master, 0.5f, 0.25f, 0.125f, 0.75f); } }
static inline void master_steps(DWORD at) { begin(at); if (at == 3) { loud(master, 0.25f); } }
static inline void mix_steps(DWORD at) { begin(at); if (at == 3) { loud(mix, 0.25f); } }
static inline void mix_matrix_steps(DWORD at) { begin(at); if (at == 3) { matrix(mix, master, 0.5f, 0.25f, 0.125f, 0.75f); } }
static inline void every_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        loud(voices[0], 0.25f);
        loud(mix, 0.25f);
        loud(master, 0.25f);
    }
}
static inline void voice_mix_steps(DWORD at) { begin(at); if (at == 3) { loud(voices[0], 0.25f); loud(mix, 0.25f); } }
static inline void mix_master_steps(DWORD at) { begin(at); if (at == 3) { loud(mix, 0.25f); loud(master, 0.25f); } }
static inline void voice_master_steps(DWORD at) { begin(at); if (at == 3) { loud(voices[0], 0.25f); loud(master, 0.25f); } }
static inline void mix_every_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        loud(mix, 0.25f);
        sides(mix, 0.5f, 0.125f);
        matrix(mix, master, 0.5f, 0.25f, 0.125f, 0.75f);
        loud(master, 0.7f);
    }
}
static inline void voice_every_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        loud(voices[0], 0.25f);
        sides(voices[0], 0.5f, 0.125f);
        matrix(voices[0], master, 0.5f, 0.25f, 0.125f, 0.75f);
    }
}
static inline void twice_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        loud(voices[0], 0.25f);
    }
    if (at == 4) {
        loud(voices[0], 0.75f);
    }
}
/* 止めている間に変える。 */
static inline void paused_steps(DWORD at) {
    begin(at);
    if (at == 2) {
        CALL(voices[0], 20, F2)(voices[0], 0, 0);
    }
    if (at == 3) {
        loud(voices[0], 0.25f);
    }
    if (at == 5) {
        start(0);
    }
}
/* 鳴らし始める拍で変える。 */
static inline void together_steps(DWORD at) {
    if (at == 1) {
        loud(voices[0], 0.25f);
    }
    begin(at);
}
/* 拍の途中で尽きて、空の間に変えて、足す。 */
static inline void starved_steps(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 600);
        start(0);
    }
    if (at == 4) {
        loud(voices[0], 0.25f);
    }
    if (at == 5) {
        submit(0, 4 * 600);
    }
}
/* 尽きる拍で変える。残りは無音の後の拍で変わるか。 */
static inline void ending_steps(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 500);
        start(0);
    }
    if (at == 2) {
        loud(voices[0], 0.25f);
    }
    if (at == 3) {
        submit(0, 4 * 600);
    }
}
/* 声の無い間に混ぜる声と主の声を変える。 */
static inline void empty_steps(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 480);
        start(0);
    }
    if (at == 3) {
        loud(mix, 0.25f);
        loud(master, 0.5f);
    }
    if (at == 5) {
        submit(0, 4 * 600);
    }
}

/* 終わらない音。 */
static inline void endless_steps(DWORD at) {
    if (at == 1) {
        submit_loops(0, 4 * SAMPLES, 255);
        start(0);
    }
}
/* エンジンを止めている間に変える。 */
static inline void quiet_between(void) { loud(voices[0], 1); }
static inline void loud_between(void) { loud(voices[0], 0.25f); }
static inline void master_between(void) { loud(master, 0.25f); }
static inline void link_between(void) {
    SEND send;
    SENDS list;
    send.flags = 0;
    send.voice = mix == NULL ? master : mix;
    list.count = 1;
    list.sends = &send;
    CALL(voices[0], 1, F1)(voices[0], (DWORD)&list);
}
static inline void halved_made(void) { flat_at(48000); matrix(voices[0], master, 0.5f, 0, 0, 0.25f); }
/* 主の声へ送る声と、まだどの声も送っていない混ぜる声。 */
static inline void apart_made(void) {
    flat_at(48000);
    CALL(engine, 6, F7)(engine, (DWORD)&mix, 2, 48000, 0, 0, 0, 0);
    loud(mix, 0.5f);
}

/* 知らせの中で変える。声 1 は後で作るので、声 0 より先に鳴る。 */
static inline void told_start(char kind, DWORD at) { if (kind == 'P' && at == 3) { loud(voices[0], 0.25f); } }
static inline void told_begun(char kind, DWORD at) { if (kind == 'b' && at == 3) { loud(voices[0], 0.25f); } }
static inline void told_end(char kind, DWORD at) { if (kind == 'Q' && at == 3) { loud(voices[0], 0.25f); } }
static inline void told_mix(char kind, DWORD at) { if (kind == 'Q' && at == 3) { loud(mix, 0.25f); } }
static inline void told_master(char kind, DWORD at) { if (kind == 'Q' && at == 3) { loud(master, 0.25f); } }
static inline void told_other(char kind, DWORD at) { if (kind == 'Q' && at == 3) { loud(voices[1], 0.25f); } }
/* SetOutputMatrix は、頼む所によって同じ拍から効く。 */
static inline void turn(Object *voice, Object *to) { matrix(voice, to, 0.5f, 0.25f, 0.125f, 0.75f); }
static inline void turned_start(char kind, DWORD at) { if (kind == 'P' && at == 3) { turn(voices[0], master); } }
static inline void turned_begun(char kind, DWORD at) { if (kind == 'b' && at == 3) { turn(voices[0], master); } }
static inline void turned_end(char kind, DWORD at) { if (kind == 'Q' && at == 3) { turn(voices[0], master); } }
static inline void turned_mix(char kind, DWORD at) { if (kind == 'Q' && at == 3) { turn(mix, master); } }
static inline void turned_mix_start(char kind, DWORD at) { if (kind == 'P' && at == 3) { turn(mix, master); } }
static inline void turned_later(char kind, DWORD at) { if (kind == 'P' && at == 3) { turn(voices[1], master); } }
/* 音量と行列を続けて変える順。 */
static inline void loud_turn_steps(DWORD at) { begin(at); if (at == 3) { loud(voices[0], 0.25f); turn(voices[0], master); } }
static inline void turn_loud_steps(DWORD at) { begin(at); if (at == 3) { turn(voices[0], master); loud(voices[0], 0.25f); } }
static inline void same_turn_steps(DWORD at) { begin(at); if (at == 3) { loud(voices[0], 1); turn(voices[0], master); } }
static inline void again_steps(DWORD at) { begin(at); if (at == 3) { loud(voices[0], 0.25f); turn(voices[0], master); } if (at == 5) { sides(voices[0], 1, 0.5f); } }
static inline void set_turn_steps(DWORD at) {
    begin(at);
    if (at == 3) {
        CALL(voices[0], 12, F2)(voices[0], bits_of(0.25f), 5);
        turn(voices[0], master);
    }
    if (at == 4) {
        CALL(engine, 10, F1)(engine, 5);
    }
}
static inline void master_turn_steps(DWORD at) { begin(at); if (at == 3) { loud(master, 0.25f); turn(voices[0], master); } }
static inline void loud_turn_between(void) { loud(voices[0], 0.25f); turn(voices[0], master); }
/* 止まっている声に、音量、行列の順で頼む。声 1 は鳴り続ける。 */
static inline void ask_both(void) { loud(voices[0], 0.25f); turn(voices[0], master); }
static inline void other_steps(DWORD at) { if (at == 1) { submit(1, 4 * 15000); start(1); } }
static inline void still_steps(DWORD at) { other_steps(at); if (at == 3) { ask_both(); } if (at == 4) { submit(0, 4 * 5000); start(0); } }
static inline void still_start_steps(DWORD at) { other_steps(at); if (at == 3) { ask_both(); submit(0, 4 * 5000); start(0); } }
static inline void start_still_steps(DWORD at) { other_steps(at); if (at == 3) { submit(0, 4 * 5000); start(0); ask_both(); } }
static inline void alone_steps(DWORD at) { if (at == 3) { ask_both(); } if (at == 4) { begin(1); } }
static inline void stopped_steps(DWORD at) { begin(at); if (at == 2) { CALL(voices[0], 20, F2)(voices[0], 0, 0); } if (at == 3) { ask_both(); } if (at == 5) { start(0); } }
static inline void stopping_steps(DWORD at) { begin(at); if (at == 3) { CALL(voices[0], 20, F2)(voices[0], 0, 0); ask_both(); } if (at == 5) { start(0); } }
static inline void hungry_steps(DWORD at) { if (at == 1) { start(0); } if (at == 3) { ask_both(); } if (at == 5) { submit(0, 4 * 5000); } }
static inline void still_set_steps(DWORD at) {
    if (at == 3) {
        CALL(voices[0], 12, F2)(voices[0], bits_of(0.25f), 5);
        turn(voices[0], master);
        CALL(engine, 10, F1)(engine, 5);
    }
    if (at == 5) {
        begin(1);
    }
}
static inline void mix_still_steps(DWORD at) { if (at == 3) { sides(mix, 0.5f, 0.125f); turn(mix, master); } if (at == 5) { begin(1); } }
static inline void mix_unsent_steps(DWORD at) { if (at == 3) { loud(mix, 0.25f); turn(voices[0], mix); } if (at == 5) { begin(1); } }
/* 先に作った声が、後の番になる。 */
static inline void first_made(void) {
    flat_at(48000);
    voices[1] = voices[0];
    voices[0] = NULL;
    make(0, 2, 48000, 16, NULL);
}
static inline void second_made(void) {
    flat_at(48000);
    make(1, 2, 48000, 16, NULL);
}
/* 呼ぶスレッドから、拍の外で続けて変える: 作った直後、作って休んだ後、鳴っている間。 */
static inline void still_ask(void) { loud(voices[0], 0.25f); turn(voices[0], master); }
static inline void fresh_made(void) { flat_at(48000); still_ask(); }
static inline void aged_made(void) { flat_at(48000); Sleep(50); still_ask(); }
static inline void played_made(void) { flat_at(48000); submit_loops(0, 4 * 15000, 255); start(0); Sleep(50); still_ask(); }
static inline void paused_made(void) { flat_at(48000); submit_loops(0, 4 * 15000, 255); start(0); Sleep(50); CALL(voices[0], 20, F2)(voices[0], 0, 0); Sleep(50); still_ask(); }
static inline void fresh_both_made(void) { through(0, FLAT, 16, 2); loud(voices[0], 0.25f); turn(voices[0], mix); }
static inline void fresh_mix_made(void) { flat_mix_made(); loud(mix, 0.25f); turn(voices[0], mix); }
static inline void aged_mix_made(void) { flat_mix_made(); Sleep(50); loud(mix, 0.25f); turn(voices[0], mix); }
static inline void fresh_other_made(void) { second_made(); still_ask(); }
static inline void still_none(DWORD at) { (void)at; }
static inline void start_first(DWORD at) { if (at == 1) { start(0); } }
/* 先に番の来る声の知らせの中で、他のスレッドが、後の声を変える。 */
static void turn_other(void) { turn(voices[1], master); }
static void loud_other(void) { loud(voices[1], 0.25f); }
static void both_other(void) { loud_other(); turn_other(); }
static void swap_other(void) { turn_other(); loud_other(); }
static inline void across_turn(char kind, DWORD at) { if (kind == 'P' && at == 3) { crossed = across(turn_other); } }
static inline void across_loud(char kind, DWORD at) { if (kind == 'P' && at == 3) { crossed = across(loud_other); } }
static inline void across_both(char kind, DWORD at) { if (kind == 'P' && at == 3) { crossed = across(both_other); } }
static inline void across_swap(char kind, DWORD at) { if (kind == 'P' && at == 3) { crossed = across(swap_other); } }
static inline void pieces_steps(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 960);
        submit(0, 4 * 5000);
        start(0);
    }
}

typedef struct {
    const char *name;
    int kind;
    DWORD rate;
    void (*made)(void);
    void (*steps)(DWORD);
    /* NULL でなければ、3 拍の後でエンジンを止めて行う。 */
    void (*between)(void);
    /* 声 0 の知らせの中で行うこと。 */
    void (*told)(char, DWORD);
    /* エンジンを作る旗 (0x8000 は 1024 標本の拍)。 */
    UINT flags;
} SCENE;

static const SCENE scenes[] = {
    {"noise", NOISE, 48000, noise_made, begin, NULL, NULL, 0}, {"mono", NOISE, 48000, mono_made, begin, NULL, NULL, 0}, {"bytes", NOISE, 48000, bytes_made, begin, NULL, NULL, 0},
    {"packed", NOISE, 48000, packed_made, begin, NULL, NULL, 0}, {"whole", NOISE, 48000, whole_made, begin, NULL, NULL, 0}, {"float", NOISE, 48000, float_made, begin, NULL, NULL, 0},
    {"half", NOISE, 48000, half_made, begin, NULL, NULL, 0}, {"third", NOISE, 48000, third_made, begin, NULL, NULL, 0}, {"loud", NOISE, 48000, loud_made, begin, NULL, NULL, 0},
    {"turned", NOISE, 48000, turned_made, begin, NULL, NULL, 0}, {"sides", NOISE, 48000, sides_made, begin, NULL, NULL, 0}, {"matrix", NOISE, 48000, matrix_made, begin, NULL, NULL, 0},
    {"submix", NOISE, 48000, submix_made, begin, NULL, NULL, 0}, {"two", NOISE, 48000, two_made, two_steps, NULL, NULL, 0},
    {"ramp.down", FLAT, 48000, flat_made, down_steps, NULL, NULL, 0}, {"ramp.up", FLAT, 48000, low_made, up_steps, NULL, NULL, 0}, {"ramp.sides", FLAT, 48000, flat_made, sides_steps, NULL, NULL, 0},
    {"ramp.matrix", FLAT, 48000, flat_made, matrix_steps, NULL, NULL, 0}, {"ramp.master", FLAT, 48000, flat_made, master_steps, NULL, NULL, 0}, {"ramp.submix", FLAT, 48000, flat_mix_made, mix_steps, NULL, NULL, 0},
    {"ramp.submix.matrix", FLAT, 48000, flat_mix_made, mix_matrix_steps, NULL, NULL, 0}, {"ramp.every", FLAT, 48000, flat_mix_made, every_steps, NULL, NULL, 0},
    {"ramp.voice.every", FLAT, 48000, flat_made, voice_every_steps, NULL, NULL, 0}, {"ramp.twice", FLAT, 48000, flat_made, twice_steps, NULL, NULL, 0},
    {"ramp.paused", FLAT, 48000, flat_made, paused_steps, NULL, NULL, 0}, {"ramp.together", FLAT, 48000, flat_made, together_steps, NULL, NULL, 0},
    {"ramp.starved", FLAT, 48000, flat_made, starved_steps, NULL, NULL, 0}, {"ramp.ending", FLAT, 48000, flat_made, ending_steps, NULL, NULL, 0}, {"ramp.empty", FLAT, 48000, flat_mix_made, empty_steps, NULL, NULL, 0},
    {"ramp.slow", FLAT, 48000, slow_made, down_steps, NULL, NULL, 0}, {"ramp.deep", FLAT, 48000, deep_made, down_steps, NULL, NULL, 0},
    {"ramp.44100", FLAT, 44100, rate_44100_made, down_steps, NULL, NULL, 0}, {"ramp.96000", FLAT, 96000, rate_96000_made, down_steps, NULL, NULL, 0},
    {"halt.none", FLAT, 48000, flat_made, endless_steps, quiet_between, NULL, 0}, {"halt.volume", FLAT, 48000, flat_made, endless_steps, loud_between, NULL, 0},
    {"halt.master", FLAT, 48000, flat_made, endless_steps, master_between, NULL, 0}, {"halt.relink", FLAT, 48000, halved_made, endless_steps, link_between, NULL, 0},
    {"halt.link", FLAT, 48000, apart_made, endless_steps, link_between, NULL, 0},
    {"told.start", FLAT, 48000, flat_made, begin, NULL, told_start, 0}, {"told.begun", FLAT, 48000, flat_made, pieces_steps, NULL, told_begun, 0},
    {"told.end", FLAT, 48000, flat_made, begin, NULL, told_end, 0}, {"told.mix", FLAT, 48000, flat_mix_made, begin, NULL, told_mix, 0},
    {"told.master", FLAT, 48000, flat_made, begin, NULL, told_master, 0}, {"told.other", FLAT, 48000, second_made, two_steps, NULL, told_other, 0},
    {"rate.1000", FLAT, 1000, rate_1000_made, down_steps, NULL, NULL, 0}, {"rate.8000", FLAT, 8000, rate_8000_made, down_steps, NULL, NULL, 0},
    {"rate.22100", FLAT, 22100, rate_22100_made, down_steps, NULL, NULL, 0}, {"rate.24000", FLAT, 24000, slow_made, down_steps, NULL, NULL, 0},
    {"rate.200000", FLAT, 200000, rate_200000_made, down_steps, NULL, NULL, 0}, {"long.48000", FLAT, 48000, flat_made, down_steps, NULL, NULL, 0x8000},
    {"long.44250", FLAT, 44250, rate_44250_made, down_steps, NULL, NULL, 0x8000},
    {"both.voice.mix", FLAT, 48000, flat_mix_made, voice_mix_steps, NULL, NULL, 0}, {"both.mix.master", FLAT, 48000, flat_mix_made, mix_master_steps, NULL, NULL, 0},
    {"both.voice.master", FLAT, 48000, flat_made, voice_master_steps, NULL, NULL, 0}, {"both.mix.every", FLAT, 48000, flat_mix_made, mix_every_steps, NULL, NULL, 0},
    {"turn.start", FLAT, 48000, flat_made, begin, NULL, turned_start, 0}, {"turn.begun", FLAT, 48000, flat_made, pieces_steps, NULL, turned_begun, 0},
    {"turn.end", FLAT, 48000, flat_made, begin, NULL, turned_end, 0}, {"turn.mix", FLAT, 48000, flat_mix_made, begin, NULL, turned_mix, 0},
    {"turn.mix.start", FLAT, 48000, flat_mix_made, begin, NULL, turned_mix_start, 0}, {"turn.later", FLAT, 48000, first_made, two_steps, NULL, turned_later, 0},
    {"turn.earlier", FLAT, 48000, second_made, two_steps, NULL, turned_later, 0},
    {"order.loud.turn", FLAT, 48000, flat_made, loud_turn_steps, NULL, NULL, 0}, {"order.turn.loud", FLAT, 48000, flat_made, turn_loud_steps, NULL, NULL, 0},
    {"order.same.turn", FLAT, 48000, flat_made, same_turn_steps, NULL, NULL, 0}, {"order.again", FLAT, 48000, flat_made, again_steps, NULL, NULL, 0},
    {"order.set.turn", FLAT, 48000, flat_made, set_turn_steps, NULL, NULL, 0}, {"order.master.turn", FLAT, 48000, flat_made, master_turn_steps, NULL, NULL, 0},
    {"halt.loud.turn", FLAT, 48000, flat_made, endless_steps, loud_turn_between, NULL, 0},
    {"still.other", FLAT, 48000, second_made, still_steps, NULL, NULL, 0}, {"still.start", FLAT, 48000, second_made, still_start_steps, NULL, NULL, 0},
    {"still.started", FLAT, 48000, second_made, start_still_steps, NULL, NULL, 0}, {"still.alone", FLAT, 48000, flat_made, alone_steps, NULL, NULL, 0},
    {"still.stopped", FLAT, 48000, flat_made, stopped_steps, NULL, NULL, 0}, {"still.stopping", FLAT, 48000, flat_made, stopping_steps, NULL, NULL, 0},
    {"still.hungry", FLAT, 48000, flat_made, hungry_steps, NULL, NULL, 0}, {"still.set", FLAT, 48000, flat_made, still_set_steps, NULL, NULL, 0},
    {"still.mix", FLAT, 48000, flat_mix_made, mix_still_steps, NULL, NULL, 0}, {"still.unsent", FLAT, 48000, flat_mix_made, mix_unsent_steps, NULL, NULL, 0},
    {"fresh.loud.turn", FLAT, 48000, fresh_made, begin, NULL, NULL, 0},
    {"aged.loud.turn", FLAT, 48000, aged_made, begin, NULL, NULL, 0},
    {"played.loud.turn", FLAT, 48000, played_made, still_none, NULL, NULL, 0},
    {"paused.loud.turn", FLAT, 48000, paused_made, start_first, NULL, NULL, 0},
    {"fresh.both", FLAT, 48000, fresh_both_made, begin, NULL, NULL, 0},
    {"fresh.mix", FLAT, 48000, fresh_mix_made, begin, NULL, NULL, 0},
    {"aged.mix", FLAT, 48000, aged_mix_made, begin, NULL, NULL, 0},
    {"fresh.other", FLAT, 48000, fresh_other_made, begin, NULL, NULL, 0},
    {"across.turn", FLAT, 48000, first_made, two_steps, NULL, across_turn, 0},
    {"across.loud", FLAT, 48000, first_made, two_steps, NULL, across_loud, 0},
    {"across.both", FLAT, 48000, first_made, two_steps, NULL, across_both, 0},
    {"across.swap", FLAT, 48000, first_made, two_steps, NULL, across_swap, 0}};
#define SCENES (sizeof scenes / sizeof scenes[0])
#define PASSES 7

static void WINAPI engine_start(void *self) {
    (void)self;
    if (left != 0) {
        opened = 1;
        act(step);
        step++;
    }
}
static void WINAPI engine_end(void *self) {
    (void)self;
    if (left != 0 && opened) {
        opened = 0;
        left--;
    }
}
static void WINAPI engine_error(void *self, LONG error) {
    (void)self;
    (void)error;
}
static void *const engine_table[] = {(void *)engine_start, (void *)engine_end, (void *)engine_error};
static Object engine_callback = {engine_table};

static inline void destroy(Object **voice) {
    if (*voice != NULL) {
        CALL(*voice, 18, F0)(*voice);
        *voice = NULL;
    }
}

/* 覚える拍が終わるまで待つ。 */
static inline void wait_passes(void) {
    wait_asked();
}

static inline void close_engine(void) { line("release", (DWORD)CALL(engine, 2, F0)(engine)); }

/* 旗 flags のエンジンに替える。 */
static inline void open_engine(UINT flags) {
    static UINT opened_with = 1;
    if (flags == opened_with) {
        return;
    }
    if (engine != NULL) {
        close_engine();
    }
    opened_with = flags;
    XAudio2Create((void **)&engine, flags, 1);
    CALL(engine, 3, F1)(engine, (DWORD)&engine_callback);
}

/* 場面を PASSES 拍の間鳴らして、声を全て壊す。chain は主の声の効果の列。 */
static inline void play(const SCENE *scene, void *chain) {
    open_engine(scene->flags);
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, scene->rate, 0, 0, (DWORD)chain, 6);
    scene->made();
    /* 作った時の音量は、鳴らし始めるまでの拍で行き渡る。 */
    Sleep(100);
    step = 0;
    act = scene->steps;
    told = scene->told;
    opened = 0;
    left = scene->between == NULL ? PASSES : 3;
    wait_passes();
    if (scene->between != NULL) {
        /* 3 拍の後、止めるまでの拍は書かない。 */
        CALL(engine, 9, F0)(engine);
        scene->between();
        left = PASSES - 3;
        CALL(engine, 8, F0)(engine);
        wait_passes();
    }
    destroy(&voices[0]);
    destroy(&voices[1]);
    destroy(&voices[2]);
    destroy(&mix);
    destroy(&beside);
    destroy(&second);
    destroy(&master);
}

#endif
