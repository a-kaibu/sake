/*
 * XAudio2 (2.9) の音量メーター (CreateAudioVolumeMeter) の答え: COM の方法、形式の確かめ、直に呼ぶ Process と、声の効果の列に置いた時の値。
 */
#include "xaudio.h"

IMPORT LONG WINAPI XAudio2Create(void **out, UINT flags, UINT processor);
IMPORT LONG WINAPI CreateAudioVolumeMeter(Object **out);

#pragma pack(push, 1)
typedef struct { Object *effect; int initial; UINT channels; } EFFECT;
typedef struct { UINT count; EFFECT *effects; } CHAIN;
typedef struct { float *data; UINT flags, frames; } PIECE;
typedef struct { const WAVE *format; UINT frames; } LOCKING;
typedef struct { float *peak, *rms; UINT channels; } LEVELS;
#pragma pack(pop)

static float peaks[8], squares[8];
static float wave_in[960 * 4];
static BYTE pcm[48000 * 4];

static void words(const char *name, const void *data, UINT count) {
    UINT i;
    put(name);
    for (i = 0; i < count; i++) {
        value("", ((const DWORD *)data)[i]);
    }
    put("\r\n");
}

static void mark(void) {
    UINT i;
    for (i = 0; i < 8; i++) {
        ((DWORD *)(void *)peaks)[i] = 0x77777777u;
        ((DWORD *)(void *)squares)[i] = 0x77777777u;
    }
}

static void show(const char *name, DWORD result, const LEVELS *levels) {
    line(name, result);
    words(" peak", peaks, 4);
    words(" rms", squares, 4);
    line(" channels", levels->channels);
}

static void ask(Object *parameters, const char *name, UINT channels, UINT size) {
    LEVELS levels = {peaks, squares, channels};
    mark();
    ((void(WINAPI *)(Object *, void *, UINT))parameters->v[4])(parameters, &levels, size);
    show(name, 0, &levels);
}

static const DWORD unknown_iid[4] = {0, 0, 0x000000c0u, 0x46000000u};
static const DWORD xapo_iid[4] = {0xa410b984u, 0x48199839u, 0x5628bea0u, 0xdb3a6baeu};
static const DWORD parameters_iid[4] = {0x26d95c66u, 0x499a80f2u, 0xe75a54adu, 0x986d1cf0u};
static const DWORD other_iid[4] = {1, 2, 3, 4};

static void identify(Object *meter) {
    static const DWORD *const iids[4] = {unknown_iid, xapo_iid, parameters_iid, other_iid};
    UINT i;
    for (i = 0; i < 4; i++) {
        Object *got = (Object *)(void *)0x55555555u;
        DWORD result = (DWORD)CALL(meter, 0, F2)(meter, (DWORD)iids[i], (DWORD)&got);
        line("qi", result);
        line(" same", got == meter ? 1u : got == NULL ? 2u : 0u);
        if (result == 0) {
            line(" release", (DWORD)CALL(got, 2, F0)(got));
        }
    }
    line("addref", (DWORD)CALL(meter, 1, F0)(meter));
    line("release", (DWORD)CALL(meter, 2, F0)(meter));
}

static void describe(Object *meter) {
    DWORD *made = NULL;
    DWORD result = (DWORD)CALL(meter, 3, F1)(meter, (DWORD)&made);
    line("properties", result);
    if (result == 0) {
        words(" clsid", made, 4);
        words(" name", made + 4, 14);
        words(" copyright", made + 4 + 128, 40);
        words(" tail", made + 4 + 256, 7);
    }
}

static void formats(Object *meter) {
    static const struct { WORD tag, channels, bits; DWORD rate; } asked[] = {
        {3, 2, 32, 48000}, {3, 1, 32, 48000}, {3, 64, 32, 48000}, {3, 65, 32, 48000}, {3, 2, 32, 999}, {3, 2, 32, 1000},
        {3, 2, 32, 200000}, {3, 2, 32, 200001}, {1, 2, 16, 48000}, {1, 2, 32, 48000}, {3, 2, 16, 48000}, {3, 0, 32, 48000},
    };
    UINT i, direction;
    for (direction = 4; direction <= 5; direction++) {
        for (i = 0; i < sizeof asked / sizeof asked[0]; i++) {
            static WAVE other = {3, 2, 48000, 384000, 8, 32, 0};
            WAVE wave = {0, 0, 0, 0, 0, 0, 0};
            WAVE *near = NULL;
            wave.tag = asked[i].tag;
            wave.channels = asked[i].channels;
            wave.rate = asked[i].rate;
            wave.bits = asked[i].bits;
            wave.align = (WORD)(wave.channels * wave.bits / 8);
            wave.average = wave.rate * wave.align;
            line(direction == 4 ? "input" : "output", (DWORD)CALL(meter, direction, F3)(meter, (DWORD)&other, (DWORD)&wave, (DWORD)&near));
            if (near != NULL) {
                words(" near", near, 10);
            }
        }
    }
}

static void masks(Object *meter) {
    static const WORD outputs[] = {1, 2, 6};
    UINT i, k;
    for (k = 0; k < 3; k++) {
        static WAVE other = {3, 0, 48000, 0, 0, 32, 0};
        other.channels = outputs[k];
        other.align = (WORD)(4 * other.channels);
        other.average = other.rate * other.align;
        for (i = 1; i <= 9; i++) {
            static WAVE wave = {1, 0, 48000, 0, 0, 16, 0};
            WAVE *near = NULL;
            wave.channels = (WORD)i;
            wave.align = (WORD)(2 * i);
            wave.average = wave.rate * wave.align;
            line("mask", (DWORD)CALL(meter, 4, F3)(meter, (DWORD)&other, (DWORD)&wave, (DWORD)&near));
            if (near != NULL) {
                words(" near", near, 6);
            }
        }
    }
    {
        static WAVE stereo = {3, 2, 48000, 384000, 8, 32, 0}, pcm16 = {1, 2, 48000, 192000, 4, 16, 0};
        line("no.near", (DWORD)CALL(meter, 4, F3)(meter, (DWORD)&stereo, (DWORD)&pcm16, 0));
    }
}

/* WAVEFORMATEXTENSIBLE で聞く。 */
static void extensible(Object *meter) {
    static WAVE other = {3, 2, 48000, 384000, 8, 32, 0};
    static struct { WAVE wave; WORD valid; DWORD mask; DWORD subtype[4]; } asked;
    static const struct { WORD channels, bits; DWORD rate, mask, kind; } cases[] = {
        {2, 32, 48000, 3, 3}, {2, 32, 48000, 0x30, 3}, {1, 32, 48000, 1, 3}, {2, 16, 48000, 3, 1}, {1, 16, 48000, 2, 1}, {2, 32, 999, 0x30, 3},
    };
    UINT i;
    for (i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        WAVE *near = NULL;
        asked.wave.tag = 0xfffe;
        asked.wave.channels = cases[i].channels;
        asked.wave.rate = cases[i].rate;
        asked.wave.bits = cases[i].bits;
        asked.wave.align = (WORD)(cases[i].channels * cases[i].bits / 8);
        asked.wave.average = cases[i].rate * asked.wave.align;
        asked.wave.extra = 22;
        asked.valid = cases[i].bits;
        asked.mask = cases[i].mask;
        asked.subtype[0] = cases[i].kind;
        asked.subtype[1] = 0x00100000u;
        asked.subtype[2] = 0xaa000080u;
        asked.subtype[3] = 0x719b3800u;
        line("extensible", (DWORD)CALL(meter, 4, F3)(meter, (DWORD)&other, (DWORD)&asked, (DWORD)&near));
        if (near != NULL) {
            words(" near", near, 10);
        }
    }
}

/* 数でない値と無限大と負の 0、少ない拍の長さで lock した時の割る数。 */
static void special(Object *meter, Object *parameters) {
    static WAVE mono = {3, 1, 48000, 192000, 4, 32, 0};
    static LOCKING locked = {&mono, 100};
    static DWORD samples[100];
    static const DWORD sets[][4] = {
        {0x3f000000u, 0x3f800000u, 0x3e800000u, 0x3f000000u},
        {0x7fc00000u, 0x3f000000u, 0x3e800000u, 0x3e000000u},
        {0x3f000000u, 0x3e800000u, 0x3e000000u, 0x7fc00000u},
        {0x3f000000u, 0x7fc00000u, 0x3f800000u, 0x3e000000u},
        {0xff800000u, 0x3f000000u, 0x3e800000u, 0x3e000000u},
        {0x80000000u, 0x80000000u, 0x80000000u, 0x80000000u},
    };
    UINT k, i;
    line("special.lock", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&locked, 1, (DWORD)&locked));
    for (k = 0; k < sizeof sets / sizeof sets[0]; k++) {
        PIECE in = {(float *)(void *)samples, 1, 4}, to = {(float *)(void *)samples, 1, 4};
        for (i = 0; i < 4; i++) {
            samples[i] = sets[k][i];
        }
        ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &to, 1);
        ask(parameters, "special", 1, 12);
    }
    CALL(meter, 9, F0)(meter);
}

static void nothing(Object *meter, Object *parameters) {
    static WAVE mono = {3, 1, 48000, 192000, 4, 32, 0};
    static LOCKING locked = {&mono, 100};
    LEVELS no_rms = {peaks, NULL, 1}, no_peak = {NULL, squares, 1};
    CALL(meter, 8, F4)(meter, 1, (DWORD)&locked, 1, (DWORD)&locked);
    mark();
    ((void(WINAPI *)(Object *, void *, UINT))parameters->v[4])(parameters, &no_rms, 12);
    words("no.rms", peaks, 2);
    mark();
    ((void(WINAPI *)(Object *, void *, UINT))parameters->v[4])(parameters, &no_peak, 12);
    words("no.peak", squares, 2);
}

static void locks(Object *meter) {
    static WAVE stereo = {3, 2, 48000, 384000, 8, 32, 0}, short_one = {1, 2, 48000, 192000, 4, 16, 0}, slow = {3, 2, 44100, 352800, 8, 32, 0};
    LOCKING from = {&stereo, 480}, pcm16 = {&short_one, 480}, other = {&slow, 441}, none = {&stereo, 0}, less = {&stereo, 100};
    line("lock.pcm", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&pcm16, 1, (DWORD)&pcm16));
    line("lock.rates", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&from, 1, (DWORD)&other));
    line("lock.frames", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&from, 1, (DWORD)&less));
    line("lock.none", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&none, 1, (DWORD)&none));
    line("lock.count", (DWORD)CALL(meter, 8, F4)(meter, 2, (DWORD)&from, 1, (DWORD)&from));
}

static void direct(Object *meter, Object *parameters) {
    static WAVE stereo = {3, 2, 48000, 384000, 8, 32, 0}, mono = {3, 1, 48000, 192000, 4, 32, 0};
    LOCKING from = {&stereo, 480}, to = {&stereo, 480};
    PIECE in = {wave_in, 1, 8}, out_piece = {wave_in, 1, 8};
    UINT i;
    line("calc.in", (DWORD)CALL(meter, 11, F1)(meter, 123));
    line("calc.out", (DWORD)CALL(meter, 12, F1)(meter, 123));
    line("initialize", (DWORD)CALL(meter, 6, F2)(meter, 0, 0));
    line("initialize.data", (DWORD)CALL(meter, 6, F2)(meter, (DWORD)&from, 4));
    line("lock.mismatch", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&from, 1, (DWORD)&(LOCKING){&mono, 480}));
    line("lock", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&from, 1, (DWORD)&to));
    line("lock.again", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&from, 1, (DWORD)&to));
    ask(parameters, "fresh", 2, 12);
    for (i = 0; i < 8; i++) {
        wave_in[2 * i] = i == 3 ? -0.75f : i & 1 ? 0.25f : 0.5f;
        wave_in[2 * i + 1] = i == 5 ? 0.125f : 0.0f;
    }
    ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &out_piece, 1);
    words("after", wave_in, 4);
    ask(parameters, "once", 2, 12);
    ask(parameters, "once.again", 2, 12);
    ask(parameters, "channels.1", 1, 12);
    ask(parameters, "size.8", 2, 8);
    ask(parameters, "size.16", 2, 16);
    ((void(WINAPI *)(Object *, void *, UINT))parameters->v[3])(parameters, wave_in, 4);
    ask(parameters, "after.set", 2, 12);
    in.frames = 0;
    ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &out_piece, 1);
    ask(parameters, "no.frames", 2, 12);
    in.frames = 8;
    in.flags = 0;
    ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &out_piece, 1);
    ask(parameters, "silent", 2, 12);
    line(" out.flags", out_piece.flags);
    line(" out.frames", out_piece.frames);
    in.flags = 1;
    ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &out_piece, 0);
    ask(parameters, "disabled", 2, 12);
    for (i = 0; i < 8; i++) {
        wave_in[2 * i] = 1.0f;
        wave_in[2 * i + 1] = -0.5f;
    }
    ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &out_piece, 1);
    ask(parameters, "second", 2, 12);
    in.flags = 1;
    ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &out_piece, 0);
    ask(parameters, "disabled.after", 2, 12);
    {
        static float other[16];
        for (i = 0; i < 16; i++) {
            ((DWORD *)(void *)other)[i] = 0x55555555u;
        }
        out_piece.data = other;
        out_piece.flags = 7;
        out_piece.frames = 3;
        ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &out_piece, 1);
        words("apart", other, 4);
        line(" flags", out_piece.flags);
        line(" frames", out_piece.frames);
        for (i = 0; i < 16; i++) {
            ((DWORD *)(void *)other)[i] = 0x55555555u;
        }
        ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &out_piece, 0);
        words("apart.disabled", other, 4);
        out_piece.data = wave_in;
    }
    CALL(meter, 7, F0)(meter);
    ask(parameters, "reset", 2, 12);
    CALL(meter, 9, F0)(meter);
}

/* 大きさの揃わない標本を、決まった数の列から作り、二乗の和の足し方を見分ける。 */
static void noise(Object *meter, Object *parameters) {
    static const WORD channels[] = {1, 2, 3, 6, 8};
    static const UINT frames[] = {480, 479, 441, 13, 7, 4, 1};
    static float samples[480 * 8];
    static WAVE wave = {3, 1, 48000, 0, 0, 32, 0};
    static LOCKING locked = {&wave, 480};
    DWORD seed = 12345;
    UINT c, f, i;
    for (c = 0; c < sizeof channels / sizeof channels[0]; c++) {
        wave.channels = channels[c];
        wave.align = (WORD)(4 * channels[c]);
        wave.average = 48000u * wave.align;
        line("noise.lock", (DWORD)CALL(meter, 8, F4)(meter, 1, (DWORD)&locked, 1, (DWORD)&locked));
        for (f = 0; f < sizeof frames / sizeof frames[0]; f++) {
            PIECE in = {samples, 1, 0}, to = {samples, 1, 0};
            LEVELS levels = {peaks, squares, channels[c]};
            in.frames = frames[f];
            for (i = 0; i < 480u * channels[c]; i++) {
                seed = seed * 1103515245u + 12345u;
                ((DWORD *)(void *)samples)[i] = (seed & 0x80000000u) | (((seed >> 8) % 8 + 120) << 23) | ((seed * 2654435761u) >> 9);
            }
            ((void(WINAPI *)(Object *, UINT, const PIECE *, UINT, PIECE *, int))meter->v[10])(meter, 1, &in, 1, &to, 1);
            mark();
            ((void(WINAPI *)(Object *, void *, UINT))parameters->v[4])(parameters, &levels, 12);
            line("frames", frames[f]);
            words(" peak", peaks, channels[c]);
            words(" rms", squares, channels[c]);
        }
        CALL(meter, 9, F0)(meter);
    }
}

static EFFECT slot;
static CHAIN chain = {1, &slot};

static void voices(void) {
    static WAVE wave = {1, 2, 48000, 192000, 4, 16, 0};
    static BUFFER buffer;
    Object *source = NULL, *meter = NULL;
    LEVELS levels = {peaks, squares, 2};
    UINT i;
    CreateAudioVolumeMeter(&meter);
    slot.effect = meter;
    slot.initial = 1;
    slot.channels = 1;
    XAudio2Create((void **)&engine, 0, 1);
    CALL(engine, 7, F7)(engine, (DWORD)&master, 2, 48000, 0, 0, 0, 6);
    line("source.mono", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&source, (DWORD)&wave, 0, bits_of(2.0f), 0, 0, (DWORD)&chain));
    slot.channels = 2;
    line("source.create", (DWORD)CALL(engine, 5, F7)(engine, (DWORD)&source, (DWORD)&wave, 0, bits_of(2.0f), 0, 0, (DWORD)&chain));
    for (i = 0; i < sizeof pcm / 4; i++) {
        ((DWORD *)(void *)pcm)[i] = i & 1 ? 0xe0001000u : 0x00004000u;
    }
    buffer.bytes = sizeof pcm;
    buffer.data = pcm;
    buffer.loops = 255;
    CALL(source, 21, F2)(source, (DWORD)&buffer, 0);
    mark();
    Sleep(100);
    line("before.start", (DWORD)CALL(source, 7, F3)(source, 0, (DWORD)&levels, 12));
    words(" peak", peaks, 4);
    words(" rms", squares, 4);
    CALL(source, 19, F2)(source, 0, 0);
    CALL(source, 12, F2)(source, bits_of(0.5f), 0);
    Sleep(300);
    mark();
    show("running", (DWORD)CALL(source, 7, F3)(source, 0, (DWORD)&levels, 12), &levels);
    levels.channels = 1;
    mark();
    show("running.1", (DWORD)CALL(source, 7, F3)(source, 0, (DWORD)&levels, 12), &levels);
    levels.channels = 2;
    mark();
    show("running.short", (DWORD)CALL(source, 7, F3)(source, 0, (DWORD)&levels, 8), &levels);
    CALL(source, 4, F2)(source, 0, 0);
    Sleep(300);
    mark();
    show("disabled", (DWORD)CALL(source, 7, F3)(source, 0, (DWORD)&levels, 12), &levels);
    CALL(source, 3, F2)(source, 0, 0);
    CALL(source, 20, F2)(source, 0, 0);
    Sleep(300);
    mark();
    show("stopped", (DWORD)CALL(source, 7, F3)(source, 0, (DWORD)&levels, 12), &levels);
    CALL(source, 18, F0)(source);
    CALL(master, 18, F0)(master);
    CALL(engine, 2, F0)(engine);
    Sleep(100);
    line("release.after", (DWORD)CALL(meter, 2, F0)(meter));
}

void entry(void) {
    Object *meter = NULL, *parameters = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    CoInitialize(NULL);
    line("create", (DWORD)CreateAudioVolumeMeter(&meter));
    identify(meter);
    describe(meter);
    formats(meter);
    masks(meter);
    extensible(meter);
    locks(meter);
    CALL(meter, 9, F0)(meter);
    CALL(meter, 0, F2)(meter, (DWORD)parameters_iid, (DWORD)&parameters);
    direct(meter, parameters);
    noise(meter, parameters);
    special(meter, parameters);
    line("release.parameters", (DWORD)CALL(parameters, 2, F0)(parameters));
    line("release.last", (DWORD)CALL(meter, 2, F0)(meter));
    voices();
    CreateAudioVolumeMeter(&meter);
    CALL(meter, 0, F2)(meter, (DWORD)parameters_iid, (DWORD)&parameters);
    nothing(meter, parameters);
    put("xaudiometer: end\r\n");
    ExitProcess(42);
}
