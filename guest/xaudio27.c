/*
 * XAudio2 2.7 (xaudio2_7.dll を CoCreateInstance で作る) の、作る・初期化する・装置を調べる・声を作る・状態を読むの答え。
 * 2.9 と並びや構造体が違うかを、0x55 で埋めた出力先の書かれた所で確かめる。
 *
 * ここで呼ばない使い方の実機の動き (CI の Windows で測った): Initialize を二度呼ぶ、主の声の無いエンジンでソース声を作ると落ちる。
 * 主の声の 0 でない旗、二つ目の主の声、nBlockAlign の合わないソース声は S_OK。
 */
#include "xaudio.h"

IMPORT LONG WINAPI CoCreateInstance(const void *clsid, void *outer, DWORD context, const void *iid, void **object);

typedef LONG(WINAPI *CLASSOBJECT)(const void *clsid, const void *iid, void **object);

IMPORT void *WINAPI LoadLibraryA(const char *name);
IMPORT void *WINAPI GetProcAddress(void *module, const char *name);

static const DWORD CLSID_XAUDIO27[] = {0x5a508685, 0x4fbaa254, 0x249a829b, 0xaf0603b0};
static const DWORD IID_XAUDIO27[] = {0x8bcf1f58, 0x45839fe7, 0xade2c68a, 0xbbc865c4};
static const DWORD IID_UNKNOWN[] = {0, 0, 0xC0, 0x46000000};
static const DWORD IID_FACTORY[] = {1, 0, 0xC0, 0x46000000};

static BYTE pcm[8192];
static DWORD words[512];

static void fill(void) {
    DWORD i;
    for (i = 0; i < 512; i++) {
        words[i] = 0x55555555u;
    }
}

/* 書かれた語の数 (後ろから数えて、埋めた値と違う最後の語まで)。 */
static DWORD written(void) {
    DWORD i = 512;
    while (i > 0 && words[i - 1] == 0x55555555u) {
        i--;
    }
    return i;
}

static void result(const char *name, LONG hr) {
    put(name);
    value(" hr", (DWORD)hr);
    put("\r\n");
}

static void dump(const char *name, DWORD count) {
    DWORD i;
    put(name);
    value(" written", written());
    for (i = 0; i < count; i++) {
        value(" ", words[i]);
    }
    put("\r\n");
}

static DWORD count_of(Object *object) {
    CALL(object, 1, F0)(object);
    return (DWORD)CALL(object, 2, F0)(object);
}

/* CoCreateInstance で作る。CI の Windows は 2.7 を COM に登録していないので、REGDB_E_CLASSNOTREG なら DLL の DllGetClassObject の
 * 作り手から作る (登録されていれば CoCreateInstance はその作り手を呼ぶ)。 */
static void *module;

static void create(const char *name, const DWORD *clsid, const DWORD *iid) {
    void *got = (void *)0x55555555;
    LONG hr = CoCreateInstance(clsid, NULL, 1, iid, &got);
    if (hr == (LONG)0x80040154) {
        CLASSOBJECT class_object = (CLASSOBJECT)GetProcAddress(module, "DllGetClassObject");
        Object *factory = NULL;
        got = (void *)0x55555555;
        hr = class_object(clsid, IID_FACTORY, (void **)&factory);
        if (factory != NULL) {
            hr = CALL(factory, 3, F3)(factory, 0, (DWORD)iid, (DWORD)&got);
            CALL(factory, 2, F0)(factory);
        }
    }
    result(name, hr);
    line("  out_null", got == NULL);
    engine = got == (void *)0x55555555 ? NULL : (Object *)got;
}

/* IXAudio2::CreateMasteringVoice (2.7): this の他に、出力先・チャンネル・周波数・旗・装置の番号・効果の列の六つ。 */
typedef LONG(WINAPI *MASTERING)(Object *, DWORD, DWORD, DWORD, DWORD, DWORD, DWORD);

static LONG mastering(Object **voice, DWORD channels, DWORD rate, DWORD flags, DWORD device) {
    return CALL(engine, 10, MASTERING)(engine, (DWORD)voice, channels, rate, flags, device, 0);
}

static void state_of(const char *name, Object *voice) {
    fill();
    CALL(voice, 25, F1)(voice, (DWORD)words);
    dump(name, 4);
}

static void details_of(const char *name, Object *voice) {
    fill();
    CALL(voice, 0, F1)(voice, (DWORD)words);
    dump(name, 4);
}

static void voices(void) {
    static WAVE wave = {1, 2, 44100, 176400, 4, 16, 0};
    Object *source = NULL;
    BUFFER buffer = {0};
    float volume = 0;
    result("master.create", mastering(&master, 0, 0, 0, 0));
    if (master == NULL) {
        return;
    }
    details_of("master.details", master);
    result("source.create", CALL(engine, 8, F7)(engine, (DWORD)&source, (DWORD)&wave, 0, bits_of(2.0f), 0, 0, 0));
    if (source == NULL) {
        return;
    }
    details_of("source.details", source);
    state_of("source.state.new", source);
    buffer.flags = 0x40;
    buffer.bytes = sizeof pcm;
    buffer.data = pcm;
    buffer.context = (void *)7;
    result("source.submit", CALL(source, 21, F2)(source, (DWORD)&buffer, 0));
    state_of("source.state.queued", source);
    result("source.start", CALL(source, 19, F2)(source, 0, 0));
    Sleep(300);
    state_of("source.state.played", source);
    result("source.stop", CALL(source, 20, F2)(source, 0, 0));
    result("source.volume", CALL(source, 12, F2)(source, bits_of(0.5f), 0));
    CALL(source, 13, F1)(source, (DWORD)&volume);
    line("source.volume.read", bits_of(volume));
    result("source.ratio", CALL(source, 26, F2)(source, bits_of(1.5f), 0));
    CALL(source, 27, F1)(source, (DWORD)&volume);
    line("source.ratio.read", bits_of(volume));
    result("source.rate", CALL(source, 28, F1)(source, 22050));
    CALL(source, 18, F0)(source);
    put("source.destroyed\r\n");
    CALL(master, 18, F0)(master);
    put("master.destroyed\r\n");
    {
        Object *voice = NULL;
        result("master.bad_device", mastering(&voice, 0, 0, 0, 100));
        voice = NULL;
        result("master.again", mastering(&voice, 6, 44100, 0, 0));
        if (voice != NULL) {
            details_of("master.again.details", voice);
            CALL(voice, 18, F0)(voice);
        }
    }
}

void entry(void) {
    void *unknown = NULL;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    result("coinitialize", CoInitialize(NULL));
    module = LoadLibraryA("xaudio2_7.dll");
    line("loaded", module != NULL);
    if (module == NULL) {
        ExitProcess(2);
    }
    create("create.iunknown", CLSID_XAUDIO27, IID_UNKNOWN);
    create("create", CLSID_XAUDIO27, IID_XAUDIO27);
    if (engine == NULL) {
        ExitProcess(1);
    }
    line("refs", count_of(engine));
    result("qi.unknown", CALL(engine, 0, F2)(engine, (DWORD)IID_UNKNOWN, (DWORD)&unknown));
    line("qi.unknown.same", unknown == (void *)engine);
    if (unknown != NULL) {
        CALL((Object *)unknown, 2, F0)((Object *)unknown);
    }
    fill();
    result("devices.early", CALL(engine, 3, F1)(engine, (DWORD)words));
    dump("  devices.early", 1);
    master = NULL;
    /* 初期化は一つのエンジンに一度だけ (二度呼ぶと実機は落ちる)。知らない旗を渡した初期化は別のエンジンで測る。 */
    result("initialize.unknown_flags", CALL(engine, 5, F2)(engine, 0x10, 0xFFFFFFFFu));
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    create("create.again", CLSID_XAUDIO27, IID_XAUDIO27);
    result("initialize", CALL(engine, 5, F2)(engine, 0, 0xFFFFFFFFu));
    fill();
    result("devices", CALL(engine, 3, F1)(engine, (DWORD)words));
    dump("  devices", 1);
    /* 装置の詳しい説明は、ID と名前を除いて役割と形式の所を書く。XAUDIO2_DEVICE_DETAILS は WCHAR[256] 二つの後に役割と
     * WAVEFORMATEXTENSIBLE。 */
    fill();
    result("details.0", CALL(engine, 4, F2)(engine, 0, (DWORD)words));
    value("  written", written());
    value(" role", words[256]);
    value(" tag_channels", words[257]);
    value(" rate", words[258]);
    value(" align_bits", words[260]);
    put("\r\n");
    value("  tail", words[261]);
    {
        DWORD i;
        for (i = 262; i < 267; i++) {
            value(" ", words[i]);
        }
    }
    put("\r\n");
    result("details.out_of_range", CALL(engine, 4, F2)(engine, 100, (DWORD)words));
    voices();
    put("releasing\r\n");
    line("release", (DWORD)CALL(engine, 2, F0)(engine));
    put("released\r\n");
    put("xaudio27: end\r\n");
    ExitProcess(42);
}
