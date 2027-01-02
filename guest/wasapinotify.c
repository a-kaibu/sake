#include "wasapi.h"
/*
 * IAudioEndpointVolume の変化の通知: 呼ばれるスレッドと時点、渡る値、呼ばれない操作、登録と解除の答え、別の実体との共有。
 */

int _fltused = 0;

typedef DWORD(WINAPI *SET_LEVEL)(void *object, float level, const GUID *context);
typedef DWORD(WINAPI *GET_LEVEL)(void *object, float *level);
typedef DWORD(WINAPI *SET_CHANNEL)(void *object, DWORD channel, float level, const GUID *context);
typedef DWORD(WINAPI *SET_MUTE)(void *object, BOOL mute, const GUID *context);
typedef DWORD(WINAPI *STEP)(void *object, const GUID *context);

static const GUID IID_ENDPOINT_VOLUME = {0x5cdf2c82u, 0x841e, 0x4546, {0x97, 0x22, 0x0c, 0xf7, 0x40, 0x78, 0x22, 0x9a}};
static const GUID CONTEXT = {0x11223344u, 0x5566, 0x7788, {1, 2, 3, 4, 5, 6, 7, 8}};

enum {
    VOLUME_REGISTER = 3,
    VOLUME_UNREGISTER,
    VOLUME_SET_MASTER_DB = 6,
    VOLUME_SET_MASTER_SCALAR,
    VOLUME_GET_MASTER_SCALAR = 9,
    VOLUME_SET_CHANNEL_SCALAR = 11,
    VOLUME_SET_MUTE = 14,
    VOLUME_STEP_UP = 17,
    VOLUME_STEP_DOWN,
};

typedef struct {
    GUID context;
    BOOL muted;
    float master;
    DWORD channels;
    float volumes[2];
} CHANGE;

typedef struct {
    const void *table;
    LONG references;
    DWORD calls;
    DWORD owner;
} LISTENER;

static DWORD bits(float value) {
    union { float f; DWORD word; } both;
    both.f = value;
    return both.word;
}

static void word(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put("\r\n");
}

static DWORD WINAPI listener_query(void *object, const GUID *iid, void **found) {
    (void)iid;
    *found = object;
    return 0;
}

static DWORD WINAPI listener_add(void *object) {
    return (DWORD)++((LISTENER *)object)->references;
}

static DWORD WINAPI listener_release(void *object) {
    return (DWORD)--((LISTENER *)object)->references;
}

/* 一回の知らせの中身。呼び返しは別のスレッドで来るので、ここに取って置き、字を書くのは元のスレッドだけにする。 */
typedef struct {
    DWORD own, context, muted, master, channels, volumes[2];
} NOTE;

static NOTE notes[16];
static volatile DWORD noted;

static DWORD WINAPI listener_notify(void *object, const CHANGE *change) {
    LISTENER *listener = object;
    DWORD at = noted;
    listener->calls++;
    if (at < sizeof notes / sizeof notes[0]) {
        notes[at].own = GetCurrentThreadId() == listener->owner;
        notes[at].context = *(const DWORD *)&change->context;
        notes[at].muted = (DWORD)change->muted;
        notes[at].master = bits(change->master);
        notes[at].channels = change->channels;
        notes[at].volumes[0] = bits(change->volumes[0]);
        notes[at].volumes[1] = bits(change->volumes[1]);
        noted = at + 1;
    }
    return 0;
}

/* 取って置いた知らせを来た順に書く。 */
static void flush(void) {
    DWORD i, j;
    for (i = 0; i < noted; i++) {
        word("  notify-own-thread", notes[i].own);
        word("  context", notes[i].context);
        word("  muted", notes[i].muted);
        word("  master", notes[i].master);
        word("  channels", notes[i].channels);
        for (j = 0; j < 2; j++) {
            word("  volume", notes[i].volumes[j]);
        }
    }
    noted = 0;
}

static const void *const LISTENER_TABLE[] = {(const void *)listener_query, (const void *)listener_add, (const void *)listener_release, (const void *)listener_notify};

static LISTENER first, second;

static void settle(const char *name, DWORD result) {
    Sleep(200);
    answer(name, result);
    flush();
    word("  calls-later", first.calls + second.calls);
    first.calls = 0;
    second.calls = 0;
}

static void *activate(void *device) {
    void *found = NULL;
    SLOT(ACTIVATE, device, DEVICE_ACTIVATE)(device, &IID_ENDPOINT_VOLUME, 0x17, NULL, &found);
    return found;
}

/* 終端の音量はシステムで一つで前の実行の値が残るので、全体の値を持つチャンネルを左にしてから両方を最大にし、消音を解く。 */
static void level_out(void *volume) {
    SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 0, NULL);
    SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 1, 0.5f, NULL);
    SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 0, 1.0f, NULL);
    SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 1, 1.0f, NULL);
}

static void changes(void *volume, void *other) {
    float level = 7.0f;
    settle("master", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.5f, &CONTEXT));
    settle("master-same", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.5f, &CONTEXT));
    settle("no-context", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_DB)(volume, -20.0f, NULL));
    settle("channel", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 1, 0.75f, &CONTEXT));
    settle("channel-same", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 1, 0.75f, &CONTEXT));
    settle("mute", SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 1, &CONTEXT));
    settle("mute-same", SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 1, &CONTEXT));
    settle("unmute", SLOT(SET_MUTE, volume, VOLUME_SET_MUTE)(volume, 0, &CONTEXT));
    settle("up", SLOT(STEP, volume, VOLUME_STEP_UP)(volume, &CONTEXT));
    SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.0f, NULL);
    Sleep(200);
    flush();
    first.calls = 0;
    second.calls = 0;
    settle("down-at-bottom", SLOT(STEP, volume, VOLUME_STEP_DOWN)(volume, &CONTEXT));
    settle("refused", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 2.0f, &CONTEXT));
    settle("from-other", SLOT(SET_LEVEL, other, VOLUME_SET_MASTER_SCALAR)(other, 0.25f, &CONTEXT));
    SLOT(GET_LEVEL, volume, VOLUME_GET_MASTER_SCALAR)(volume, &level);
    word("shared", bits(level));
}

void entry(void) {
    void *enumerator = NULL, *device = NULL, *volume, *other;
    out = GetStdHandle((DWORD)-11);
    put("wasapinotify: start\r\n");
    first.table = second.table = LISTENER_TABLE;
    first.references = second.references = 1;
    first.owner = second.owner = GetCurrentThreadId();
    CoInitialize(NULL);
    CoCreateInstance(&ENUMERATOR, NULL, 0x17, &IID_ENUMERATOR, &enumerator);
    SLOT(PICK, enumerator, ENUMERATOR_GET_DEFAULT_AUDIO_ENDPOINT)(enumerator, 0, 0, &device);
    volume = activate(device);
    other = activate(device);
    if (usable(volume) && usable(other)) {
        level_out(volume);
        settle("first-db", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_DB)(volume, 1.0f, NULL));
        settle("first-channel", SLOT(SET_CHANNEL, volume, VOLUME_SET_CHANNEL_SCALAR)(volume, 0, 2.0f, NULL));
        settle("first-unregister", SLOT(WORD_OUT, volume, VOLUME_UNREGISTER)(volume, &first));
        settle("register", SLOT(WORD_OUT, volume, VOLUME_REGISTER)(volume, &first));
        word("  references", (DWORD)first.references);
        settle("register-again", SLOT(WORD_OUT, volume, VOLUME_REGISTER)(volume, &first));
        word("  references", (DWORD)first.references);
        settle("register-second", SLOT(WORD_OUT, volume, VOLUME_REGISTER)(volume, &second));
        changes(volume, other);
        settle("unregister", SLOT(WORD_OUT, volume, VOLUME_UNREGISTER)(volume, &first));
        word("  references", (DWORD)first.references);
        settle("unregister-again", SLOT(WORD_OUT, volume, VOLUME_UNREGISTER)(volume, &first));
        word("  references", (DWORD)first.references);
        settle("unregister-third", SLOT(WORD_OUT, volume, VOLUME_UNREGISTER)(volume, &first));
        word("  references", (DWORD)first.references);
        settle("unregister-elsewhere", SLOT(WORD_OUT, other, VOLUME_UNREGISTER)(other, &second));
        settle("register-first", SLOT(WORD_OUT, volume, VOLUME_REGISTER)(volume, &first));
        word("release-other", release(other));
        word("release", release(volume));
        word("  references", (DWORD)first.references);
        word("  second-references", (DWORD)second.references);
        volume = activate(device);
        settle("after-release", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.75f, NULL));
        word("  references", (DWORD)first.references);
        settle("unregister-after", SLOT(WORD_OUT, volume, VOLUME_UNREGISTER)(volume, &first));
        word("  references", (DWORD)first.references);
        SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 1.0f, NULL);
        word("release", release(volume));
    }
    volume = activate(device);
    other = activate(device);
    if (usable(volume) && usable(other)) {
        settle("register-one", SLOT(WORD_OUT, volume, VOLUME_REGISTER)(volume, &first));
        settle("unregister-other", SLOT(WORD_OUT, other, VOLUME_UNREGISTER)(other, &first));
        word("  references", (DWORD)first.references);
        settle("after-other", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 0.5f, NULL));
        word("release-other", release(other));
        settle("after-other-released", SLOT(SET_LEVEL, volume, VOLUME_SET_MASTER_SCALAR)(volume, 1.0f, NULL));
        word("release", release(volume));
        word("  references", (DWORD)first.references);
    }
    put("wasapinotify: end\r\n");
    ExitProcess(42);
}
