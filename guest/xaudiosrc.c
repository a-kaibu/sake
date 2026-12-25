/*
 * XAudio2 (2.9) の周波数の変換の後の標本を、主の声に置いた自作の効果 (XAPO) で取り出して書くゲスト。
 *
 * 場面ごとに、鳴り始めた拍の初めの 96 標本、拍の継ぎ目の前後の 8 標本を、番号と左右の単精度のビットで書く。
 */
#include "xaudiocapture.h"

static inline void source_at(WORD channels, DWORD rate, DWORD bits, UINT flags) {
    WAVE wave;
    wave.tag = bits == 32 ? 3 : 1;
    wave.channels = channels;
    wave.rate = rate;
    wave.bits = (WORD)bits;
    wave.align = (WORD)(channels * bits / 8);
    wave.average = rate * wave.align;
    wave.extra = 0;
    fill(NOISE, channels, bits);
    CALL(engine, 5, F7)(engine, (DWORD)&voices[0], (DWORD)&wave, flags, 0x41000000, (DWORD)&voice_callbacks[0], 0, 0);
}
static void ratio_to(float ratio) { CALL(voices[0], 26, F2)(voices[0], bits_of(ratio), 0); }

static void half_rate(void) { source_at(2, 24000, 16, 0); }
static void cd_rate(void) { source_at(2, 44100, 16, 0); }
static void low_rate(void) { source_at(2, 22050, 16, 0); }
static void eight_rate(void) { source_at(2, 8000, 16, 0); }
static void double_rate(void) { source_at(2, 96000, 16, 0); }
static void mono_rate(void) { source_at(1, 32000, 16, 0); }
static void up_ratio(void) { source_at(2, 48000, 16, 0); ratio_to(1.5f); }
static void down_ratio(void) { source_at(2, 48000, 16, 0); ratio_to(0.3f); }
static void odd_ratio(void) { source_at(2, 44100, 16, 0); ratio_to(1.2345f); }
static void floats_rate(void) { source_at(2, 24000, 32, 0); }
static void filtered_rate(void) {
    FILTER filter = {0, 0.125f, 1.0f};
    source_at(2, 24000, 16, 8);
    CALL(voices[0], 8, F2)(voices[0], (DWORD)&filter, 0);
}
static void plain_steps(DWORD at) { begin(at); }
static void change_steps_src(DWORD at) {
    begin(at);
    if (at == 3) {
        ratio_to(0.5f);
    }
    if (at == 4) {
        ratio_to(2.0f);
    }
}
static void gap_steps(DWORD at) {
    if (at == 1) {
        submit(0, 4 * 317);
        submit(0, 4 * 5000);
        start(0);
    }
}

static const SCENE rated[] = {
    {"half", NOISE, 48000, half_rate, plain_steps, NULL, NULL, 0}, {"cd", NOISE, 48000, cd_rate, plain_steps, NULL, NULL, 0},
    {"low", NOISE, 48000, low_rate, plain_steps, NULL, NULL, 0}, {"eight", NOISE, 48000, eight_rate, plain_steps, NULL, NULL, 0},
    {"double", NOISE, 48000, double_rate, plain_steps, NULL, NULL, 0}, {"mono", NOISE, 48000, mono_rate, plain_steps, NULL, NULL, 0},
    {"up", NOISE, 48000, up_ratio, plain_steps, NULL, NULL, 0}, {"down", NOISE, 48000, down_ratio, plain_steps, NULL, NULL, 0},
    {"odd", NOISE, 48000, odd_ratio, plain_steps, NULL, NULL, 0}, {"floats", NOISE, 48000, floats_rate, plain_steps, NULL, NULL, 0},
    {"filtered", NOISE, 48000, filtered_rate, plain_steps, NULL, NULL, 0}, {"change", NOISE, 48000, cd_rate, change_steps_src, NULL, NULL, 0},
    {"pieces", NOISE, 48000, cd_rate, gap_steps, NULL, NULL, 0}};

static void show(void) {
    DWORD quantum = kept / PASSES;
    DWORD i;
    value("frames", kept);
    put("\r\n");
    for (i = quantum; i < kept; i++) {
        DWORD within = i % quantum;
        if (i >= quantum + 96 && within >= 8 && within < quantum - 8) {
            continue;
        }
        put_hex(i - quantum);
        put(" ");
        put_hex(bits_of(heard[2 * i]));
        put(" ");
        put_hex(bits_of(heard[2 * i + 1]));
        put("\r\n");
    }
}

void entry(void) {
    DWORD i;
    CHAIN *chain = capture_chain();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudiosrc: start\r\n");
    CoInitialize(NULL);
    for (i = 0; i < sizeof rated / sizeof rated[0]; i++) {
        kept = 0;
        play(&rated[i], chain);
        put("== ");
        put(rated[i].name);
        put(" ");
        show();
    }
    close_engine();
    put("xaudiosrc: end\r\n");
    ExitProcess(42);
}
