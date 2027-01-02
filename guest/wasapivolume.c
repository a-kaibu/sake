#include "wasapi.h"
/*
 * 既定の出力の終端の IAudioEndpointVolume: IMMDevice::Activate の答え、各方法の答え、段とデシベルの対応、引数の誤り。
 */

int _fltused = 0;

typedef DWORD(WINAPI *SET_LEVEL)(void *object, float level, const GUID *context);
typedef DWORD(WINAPI *GET_LEVEL)(void *object, float *level);
typedef DWORD(WINAPI *SET_CHANNEL)(void *object, DWORD channel, float level, const GUID *context);
typedef DWORD(WINAPI *GET_CHANNEL)(void *object, DWORD channel, float *level);
typedef DWORD(WINAPI *SET_MUTE)(void *object, BOOL mute, const GUID *context);
typedef DWORD(WINAPI *STEP)(void *object, const GUID *context);
typedef DWORD(WINAPI *THREE_OUT)(void *object, void *first, void *second, void *third);

static const GUID IID_ENDPOINT_VOLUME = {0x5cdf2c82u, 0x841e, 0x4546, {0x97, 0x22, 0x0c, 0xf7, 0x40, 0x78, 0x22, 0x9a}};
static const GUID IID_ENDPOINT_VOLUME_EX = {0x66e11784u, 0xf695, 0x4f28, {0xa5, 0x05, 0xa7, 0x08, 0x00, 0x81, 0xa7, 0x8f}};

enum {
    VOLUME_REGISTER = 3,
    VOLUME_UNREGISTER,
    VOLUME_CHANNEL_COUNT,
    VOLUME_SET_MASTER_DB,
    VOLUME_SET_MASTER_SCALAR,
    VOLUME_GET_MASTER_DB,
    VOLUME_GET_MASTER_SCALAR,
    VOLUME_SET_CHANNEL_DB,
    VOLUME_SET_CHANNEL_SCALAR,
    VOLUME_GET_CHANNEL_DB,
    VOLUME_GET_CHANNEL_SCALAR,
    VOLUME_SET_MUTE,
    VOLUME_GET_MUTE,
    VOLUME_STEP_INFO,
    VOLUME_STEP_UP,
    VOLUME_STEP_DOWN,
    VOLUME_HARDWARE,
    VOLUME_RANGE,
    VOLUME_CHANNEL_RANGE,
};

typedef DWORD(WINAPI *CHANNEL_RANGE)(void *object, DWORD channel, float *low, float *high, float *step);

static DWORD bits(float value) {
    union { float f; DWORD word; } both;
    both.f = value;
    return both.word;
}

static float real(DWORD word) {
    union { float f; DWORD word; } both;
    both.word = word;
    return both.f;
}

static void word(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

static void levels(void *volume) {
    float db = 7.0f, scalar = 7.0f, left = 7.0f, right = 7.0f, left_db = 7.0f, right_db = 7.0f;
    SLOT(GET_LEVEL, volume, VOLUME_GET_MASTER_DB)(volume, &db);
    SLOT(GET_LEVEL, volume, VOLUME_GET_MASTER_SCALAR)(volume, &scalar);
    SLOT(GET_CHANNEL, volume, VOLUME_GET_CHANNEL_SCALAR)(volume, 0, &left);
    SLOT(GET_CHANNEL, volume, VOLUME_GET_CHANNEL_SCALAR)(volume, 1, &right);
    SLOT(GET_CHANNEL, volume, VOLUME_GET_CHANNEL_DB)(volume, 0, &left_db);
    SLOT(GET_CHANNEL, volume, VOLUME_GET_CHANNEL_DB)(volume, 1, &right_db);
    put("  db=");
    put_hex(bits(db));
    put(" scalar=");
    put_hex(bits(scalar));
    put(" left=");
    put_hex(bits(left));
    put(",");
    put_hex(bits(left_db));
    put(" right=");
    put_hex(bits(right));
    put(",");
    put_hex(bits(right_db));
    put("\r\n");
}

static void scalars(void *volume) {
    static const DWORD VALUES[] = {0x00000000, 0x3c23d70a, 0x3ca3d70a, 0x3d4ccccd, 0x3dcccccd, 0x3e4ccccd, 0x3e800000, 0x3eaaaaab, 0x3f000000, 0x3f19999a,
        0x3f400000, 0x3f4ccccd, 0x3f666666, 0x3f7d70a4, 0x3f800000, 0xbdcccccd, 0x3f8ccccd, 0x7fc00000};
    DWORD i;
    for (i = 0; i < sizeof VALUES / sizeof VALUES[0]; i++) {
        word("set-scalar", VALUES[i]);
        answer("  hr", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, real(VALUES[i]), NULL));
        levels(volume);
    }
}

static void decibels(void *volume, float low, float high) {
    float values[10];
    DWORD i;
    values[0] = low;
    values[1] = high;
    values[2] = low - 1.0f;
    values[3] = high + 1.0f;
    values[4] = -0.01f;
    values[5] = -3.5f;
    values[6] = -10.0f;
    values[7] = -20.0f;
    values[8] = -40.0f;
    values[9] = real(0x7fc00000);
    for (i = 0; i < 10; i++) {
        word("set-db", bits(values[i]));
        answer("  hr", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_DB)(volume, values[i], NULL));
        levels(volume);
    }
}

static void steps(void *volume) {
    static const DWORD STARTS[] = {0x00000000, 0x3e800000, 0x3f000000, 0x3f800000};
    DWORD i, j;
    for (i = 0; i < 4; i++) {
        DWORD step = 7, count = 7;
        word("step-from", STARTS[i]);
        SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, real(STARTS[i]), NULL);
        SLOT(TWO_OUT, volume, VOLUME_STEP_INFO)(volume, &step, &count);
        word("  step", step);
        word("  count", count);
        answer("  up", SLOT(STEP, volume, VOLUME_STEP_UP)(volume, NULL));
        levels(volume);
        for (j = 0; j < 2; j++) {
            answer("  down", SLOT(STEP, volume, VOLUME_STEP_DOWN)(volume, NULL));
            levels(volume);
        }
    }
}

static void rounding(void *volume) {
    static const DWORD STARTS[] = {0x3c75c28f, 0x3cf5c28f, 0x3d4ccccd, 0x3e8a3d71, 0x3f7d70a4, 0x3f7fbe77};
    DWORD i;
    for (i = 0; i < sizeof STARTS / sizeof STARTS[0]; i++) {
        DWORD step = 7, count = 7;
        word("round-from", STARTS[i]);
        SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, real(STARTS[i]), NULL);
        SLOT(TWO_OUT, volume, VOLUME_STEP_INFO)(volume, &step, &count);
        word("  step", step);
        answer("  down", SLOT(STEP, volume, VOLUME_STEP_DOWN)(volume, NULL));
        levels(volume);
    }
}

static void numberless(void *volume) {
    SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.5f, NULL);
    answer("nan-channel", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 1, real(0x7fc00000), NULL));
    levels(volume);
    answer("nan-channel-db", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_DB)(volume, 0, real(0x7fc00000), NULL));
    levels(volume);
    SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.5f, NULL);
    answer("nan-master", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, real(0x7fc00000), NULL));
    levels(volume);
    answer("infinite-db", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_DB)(volume, real(0xff800000), NULL));
    levels(volume);
}

static void channels(void *volume) {
    SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 1.0f, NULL);
    answer("left-half", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 0, 0.5f, NULL));
    levels(volume);
    answer("right-quarter", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 1, 0.25f, NULL));
    levels(volume);
    answer("master-full", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 1.0f, NULL));
    levels(volume);
    answer("master-half", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.5f, NULL));
    levels(volume);
    answer("master-zero", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.0f, NULL));
    levels(volume);
    answer("master-again", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.8f, NULL));
    levels(volume);
    answer("left-db", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_DB)(volume, 0, -6.0f, NULL));
    levels(volume);
    answer("master-db", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_DB)(volume, -12.0f, NULL));
    levels(volume);
}

static void mistakes(void *volume) {
    float level = 7.0f;
    BOOL mute = 7;
    DWORD one = 7;
    answer("channel-2", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 2, 0.5f, NULL));
    answer("channel-2-db", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_DB)(volume, 2, -1.0f, NULL));
    answer("channel-2-get", SLOT(GET_CHANNEL, volume, VOLUME_GET_CHANNEL_SCALAR)(volume, 2, &level));
    word("  level", bits(level));
    answer("channel-big", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 0, 1.5f, NULL));
    answer("null-count", SLOT(WORD_OUT, volume, VOLUME_CHANNEL_COUNT)(volume, NULL));
    answer("null-db", SLOT(GET_LEVEL, volume, VOLUME_GET_MASTER_DB)(volume, NULL));
    answer("null-scalar", SLOT(GET_LEVEL, volume, VOLUME_GET_MASTER_SCALAR)(volume, NULL));
    answer("null-channel", SLOT(GET_CHANNEL, volume, VOLUME_GET_CHANNEL_SCALAR)(volume, 0, NULL));
    answer("null-mute", SLOT(WORD_OUT, volume, VOLUME_GET_MUTE)(volume, NULL));
    answer("null-step", SLOT(TWO_OUT, volume, VOLUME_STEP_INFO)(volume, NULL, &one));
    word("  one", one);
    answer("null-hardware", SLOT(WORD_OUT, volume, VOLUME_HARDWARE)(volume, NULL));
    answer("null-notify", SLOT(WORD_OUT, volume, VOLUME_REGISTER)(volume, NULL));
    answer("null-unnotify", SLOT(WORD_OUT, volume, VOLUME_UNREGISTER)(volume, NULL));
    answer("mute-on", SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 1, NULL));
    answer("mute-on-again", SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 1, NULL));
    answer("get-mute", SLOT(WORD_OUT, volume, VOLUME_GET_MUTE)(volume, &mute));
    word("  mute", mute);
    answer("mute-off", SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 0, NULL));
    answer("mute-off-again", SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 0, NULL));
    answer("mute-two", SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 2, NULL));
    answer("get-mute", SLOT(WORD_OUT, volume, VOLUME_GET_MUTE)(volume, &mute));
    word("  mute", mute);
    SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 0, NULL);
    answer("set-same", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.5f, NULL));
    answer("set-same-again", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.5f, NULL));
}

static void *activate(void *device, const char *name, const GUID *iid) {
    void *found = KEPT;
    SetLastError(1234u);
    answer(name, SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, iid, 0x17, NULL, &found));
    pointer("made", found);
    return found;
}

void entry(void) {
    void *enumerator = NULL, *device = NULL, *volume, *again, *extended = KEPT;
    DWORD count = 7, hardware = 7;
    float low = 7.0f, high = 7.0f, step = 7.0f;
    out = GetStdHandle((DWORD)-11);
    put("wasapivolume: start\r\n");
    CoInitialize(NULL);
    CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator);
    SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 0, 0, &device);
    volume = activate(device, "volume", &IID_ENDPOINT_VOLUME);
    again = activate(device, "volume-again", &IID_ENDPOINT_VOLUME);
    word("same", volume == again);
    if (usable(volume)) {
        word("add", SLOT(PLAIN, volume, ADD_REF)(volume));
        word("release", release(volume));
        faces("volume", volume);
        answer("extended", SLOT(QUERY, volume, QUERY_INTERFACE)(volume, &IID_ENDPOINT_VOLUME_EX, &extended));
        pointer("extended", extended);
        if (usable(extended)) {
            float low_0 = 7.0f, high_0 = 7.0f, step_0 = 7.0f;
            word("extended-same", extended == volume);
            answer("channel-range", SLOT(CHANNEL_RANGE, extended, VOLUME_CHANNEL_RANGE)(extended, 1, &low_0, &high_0, &step_0));
            word("  low", bits(low_0));
            word("  high", bits(high_0));
            word("  step", bits(step_0));
            answer("channel-range-2", SLOT(CHANNEL_RANGE, extended, VOLUME_CHANNEL_RANGE)(extended, 2, &low_0, &high_0, &step_0));
            answer("channel-range-null", SLOT(CHANNEL_RANGE, extended, VOLUME_CHANNEL_RANGE)(extended, 0, NULL, &high_0, &step_0));
            word("extended-release", release(extended));
        }
        answer("count", SLOT(WORD_OUT, volume, VOLUME_CHANNEL_COUNT)(volume, &count));
        word("  channels", count);
        answer("range", SLOT(THREE_OUT, volume, VOLUME_RANGE)(volume, &low, &high, &step));
        word("  low", bits(low));
        word("  high", bits(high));
        word("  step", bits(step));
        answer("hardware", SLOT(WORD_OUT, volume, VOLUME_HARDWARE)(volume, &hardware));
        word("  mask", hardware);
        /* 終端の音量はシステムで一つで前の実行の値が残るので、全体の値を持つチャンネルを左にしてから両方を最大にし、消音を解く。 */
        SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 0, NULL);
        SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 1, 0.5f, NULL);
        SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 0, 1.0f, NULL);
        SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 1, 1.0f, NULL);
        put("initial\r\n");
        levels(volume);
        scalars(volume);
        decibels(volume, low, high);
        steps(volume);
        rounding(volume);
        numberless(volume);
        channels(volume);
        mistakes(volume);
        SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 1.0f, NULL);
        word("release-again", release(again));
        word("release-last", release(volume));
    }
    put("wasapivolume: end\r\n");
    ExitProcess(42);
}
