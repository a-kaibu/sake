#include "wasapi.h"
/*
 * IAudioClient の用意の縦断シナリオ (体験版 35b2 の FMOD): 用意の前の答え、混ぜる形式、周期、形式の受け入れ、共有モードの用意、
 * 区画の大きさ。混ぜる形式は、共有モードの標準の 48000 Hz・2 チャンネル・32 ビットの浮動小数点の機械で測った。
 */

static const GUID PCM = {1, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};
static const GUID FLOATING = {3, 0, 0x10, {0x80, 0, 0, 0xaa, 0, 0x38, 0x9b, 0x71}};

static void shape(const FORMAT *seen) {
    line("  tag", seen->tag);
    line("  channels", seen->channels);
    line("  rate", seen->rate);
    line("  average", seen->average);
    line("  align", seen->align);
    line("  bits", seen->bits);
    line("  extra", seen->extra);
    if (seen->extra >= 22) {
        line("  valid", seen->valid);
        line("  mask", seen->mask);
        line("  kind", seen->kind.a);
    }
}

static FORMAT format;

static const FORMAT *wide(DWORD rate, unsigned short channels, unsigned short bits, const GUID *kind) {
    format.tag = 0xFFFE;
    format.channels = channels;
    format.rate = rate;
    format.bits = bits;
    format.align = (unsigned short)(channels * bits / 8);
    format.average = rate * format.align;
    format.extra = 22;
    format.valid = bits;
    format.mask = channels == 1 ? 4 : channels == 2 ? 3 : channels == 4 ? 0x33 : channels == 6 ? 0x3F : 0x63F;
    format.kind = *kind;
    return &format;
}

static const FORMAT *plain(unsigned short tag, DWORD rate, unsigned short channels, unsigned short bits) {
    wide(rate, channels, bits, &PCM);
    format.tag = tag;
    format.extra = 0;
    return &format;
}

static void before(const char *name, void *client) {
    DWORD words[2] = {0x55, 0x66};
    void *service = KEPT;
    put(name);
    put("\r\n");
    answer("  size", SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, words));
    line("  word", words[0]);
    words[0] = 0x55;
    /* 遅れの問い合わせの最後のエラーは走らせるたびに変わるので書かない。 */
    line("  latency", SLOT(WORD_OUT, client, CLIENT_GET_STREAM_LATENCY)(client, words));
    SetLastError(1234u);
    line("  word", words[0]);
    line("  word", words[1]);
    words[0] = 0x55;
    answer("  padding", SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, words));
    line("  word", words[0]);
    answer("  stop", SLOT(PLAIN, client, CLIENT_STOP)(client));
    answer("  reset", SLOT(PLAIN, client, CLIENT_RESET)(client));
    answer("  event", SLOT(WORD_OUT, client, CLIENT_SET_EVENT_HANDLE)(client, NULL));
    answer("  service", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, &service));
    pointer("service", service);
}

static void ask(const char *name, void *client, DWORD mode, const FORMAT *wanted) {
    FORMAT *closest = KEPT;
    answer(name, SLOT(SUPPORTED, client, CLIENT_IS_FORMAT_SUPPORTED)(client, mode, wanted, &closest));
    pointer("closest", closest);
    if (usable(closest)) {
        shape(closest);
        CoTaskMemFree(closest);
    }
}

/* 新しいクライアントを用意して、区画の大きさと遅れを書く。用意の最後のエラーは、初めの用意の他は走らせるたびに変わるので書かない。 */
static void prepare(const char *name, DWORD mode, DWORD flags, DWORD length, DWORD period, const FORMAT *wanted) {
    void *client = speaker();
    DWORD words[2] = {0x55, 0x66};
    line(name, SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, mode, flags, length, period, wanted, NULL));
    if (SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, words) == 0) {
        line("  size", words[0]);
        line("  latency", SLOT(WORD_OUT, client, CLIENT_GET_STREAM_LATENCY)(client, words));
        line("  latency", words[0]);
        line("  latency", words[1]);
    }
    release(client);
    SetLastError(1234u);
}

void entry(void) {
    static const DWORD LENGTHS[] = {0, 1, 100000, 200000, 210000, 213333, 220000, 300000, 400000, 426666, 500000, 1000000, 5000000, 20000000, 20000001, 30000000};
    static const GUID *const SERVICES[] = {&IID_RENDER, &IID_CAPTURE, &IID_UNKNOWN, &IID_CLIENT};
    static const char *const NAMES[] = {"service.render", "service.capture", "service.unknown", "service.client"};
    void *client, *first = NULL;
    FORMAT *mix = KEPT, *mixed = KEPT;
    long long periods[2] = {0x55, 0x66};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("wasapiclient: start\r\n");
    line("initialize", CoInitialize(NULL));
    client = speaker();
    before("before", client);
    answer("start", SLOT(PLAIN, client, CLIENT_START)(client));
    answer("mix", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mix));
    pointer("mix", mix);
    shape(mix);
    answer("mix.again", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, &mixed));
    line("same", mix == mixed);
    CoTaskMemFree(mixed);
    answer("mix.null", SLOT(WORD_OUT, client, CLIENT_GET_MIX_FORMAT)(client, NULL));
    answer("period", SLOT(TWO_OUT, client, CLIENT_GET_DEVICE_PERIOD)(client, &periods[0], &periods[1]));
    line("  usual", (DWORD)periods[0]);
    line("  usual", (DWORD)(periods[0] >> 32));
    line("  least.some", periods[1] > 0 && periods[1] <= periods[0]);
    answer("period.usual", SLOT(TWO_OUT, client, CLIENT_GET_DEVICE_PERIOD)(client, &periods[0], NULL));
    answer("period.least", SLOT(TWO_OUT, client, CLIENT_GET_DEVICE_PERIOD)(client, NULL, &periods[1]));
    answer("period.null", SLOT(TWO_OUT, client, CLIENT_GET_DEVICE_PERIOD)(client, NULL, NULL));

    ask("mix.itself", client, 0, mix);
    ask("float", client, 0, wide(48000, 2, 32, &FLOATING));
    ask("float.44100", client, 0, wide(44100, 2, 32, &FLOATING));
    ask("float.24000", client, 0, wide(24000, 2, 32, &FLOATING));
    ask("float.mono", client, 0, wide(48000, 1, 32, &FLOATING));
    ask("float.six", client, 0, wide(48000, 6, 32, &FLOATING));
    ask("float.plain", client, 0, plain(3, 48000, 2, 32));
    ask("pcm16", client, 0, wide(48000, 2, 16, &PCM));
    ask("pcm16.44100", client, 0, wide(44100, 2, 16, &PCM));
    ask("pcm16.mono", client, 0, wide(48000, 1, 16, &PCM));
    ask("pcm16.plain", client, 0, plain(1, 48000, 2, 16));
    ask("pcm16.plain.44100", client, 0, plain(1, 44100, 2, 16));
    ask("pcm8", client, 0, wide(48000, 2, 8, &PCM));
    ask("pcm24", client, 0, wide(48000, 2, 24, &PCM));
    ask("pcm32", client, 0, wide(48000, 2, 32, &PCM));
    ask("mode.bad", client, 2, wide(48000, 2, 32, &FLOATING));
    wide(48000, 2, 32, &FLOATING);
    answer("closest.null", SLOT(SUPPORTED, client, CLIENT_IS_FORMAT_SUPPORTED)(client, 0, &format, NULL));
    format.mask = 0;
    ask("mask.none", client, 0, &format);
    format.mask = 3;
    format.align = 4;
    ask("align.bad", client, 0, &format);
    format.align = 8;
    format.average = 1;
    ask("average.bad", client, 0, &format);
    mixed = KEPT;
    answer("format.null", SLOT(SUPPORTED, client, CLIENT_IS_FORMAT_SUPPORTED)(client, 0, NULL, &mixed));
    pointer("closest", mixed);

    /* 初めの用意だけは、最後のエラーがいつも同じになる。 */
    first = speaker();
    answer("first", SLOT(INITIALIZE, first, CLIENT_INITIALIZE)(first, 0, 0, 400000, 0, mix, NULL));
    release(first);
    first = NULL;
    for (i = 0; i < sizeof LENGTHS / sizeof LENGTHS[0]; i++) {
        put("length ");
        put_hex(LENGTHS[i]);
        put("\r\n");
        prepare(" prepare", 0, 0, LENGTHS[i], 0, mix);
    }
    prepare("periodic", 0, 0, 400000, 100000, mix);
    prepare("flags.bad", 0, 1, 400000, 0, mix);
    prepare("mode.bad", 2, 0, 400000, 0, mix);
    prepare("format.null", 0, 0, 400000, 0, NULL);
    wide(44100, 2, 32, &FLOATING);
    prepare("format.44100", 0, 0, 400000, 0, &format);
    wide(48000, 2, 16, &PCM);
    prepare("format.pcm16", 0, 0, 400000, 0, &format);
    wide(48000, 1, 32, &FLOATING);
    prepare("format.mono", 0, 0, 400000, 0, &format);

    wide(48000, 2, 32, &FLOATING);
    format.align = 4;
    prepare("format.align", 0, 0, 400000, 0, &format);
    wide(48000, 2, 32, &FLOATING);
    format.average = 1;
    prepare("format.average", 0, 0, 400000, 0, &format);

    line("prepare", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 400000, 0, mix, NULL));
    SetLastError(1234u);
    answer("prepare.again", SLOT(INITIALIZE, client, CLIENT_INITIALIZE)(client, 0, 0, 400000, 0, mix, NULL));
    before("after", client);
    answer("size.null", SLOT(WORD_OUT, client, CLIENT_GET_BUFFER_SIZE)(client, NULL));
    answer("padding.null", SLOT(WORD_OUT, client, CLIENT_GET_CURRENT_PADDING)(client, NULL));
    for (i = 0; i < sizeof NAMES / sizeof NAMES[0]; i++) {
        void *service = KEPT, *again = KEPT;
        answer(NAMES[i], SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, SERVICES[i], &service));
        pointer("made", service);
        if (usable(service)) {
            SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, SERVICES[i], &again);
            line("  same", again == service);
            line("  first", first == NULL || first == service);
            first = service;
            release(again);
            faces(" service", service);
            answer("  release", release(service));
        }
    }
    answer("service.null", SLOT(QUERY, client, CLIENT_GET_SERVICE)(client, &IID_RENDER, NULL));
    faces("client", client);
    answer("client.release", release(client));
    CoTaskMemFree(mix);
    CoUninitialize();
    put("wasapiclient: end\r\n");
    ExitProcess(42);
}
