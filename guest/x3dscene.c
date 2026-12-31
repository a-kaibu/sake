/*
 * X3DAudioCalculate の振り分けのほかの答え: 距離の曲線、音の円錐、ドップラー、多チャンネルの発音体、向きの変わった聴き手、旗ごとの
 * 書く所、遅れ、数の誤りの旗。x3daudio1_7.dll と xaudio2_9.dll の二つを同じ入力で呼ぶ。
 */
#include "x3d.h"

static const POINT_ fall[] = {{0, 1}, {0.25f, 0.5f}, {0.5f, 0.75f}, {1, 0.125f}};
static const POINT_ rise[] = {{0, 0.25f}, {1, 2}};
static const POINT_ steps[] = {{0, 0}, {0.125f, 1}, {0.25f, 0.25f}, {0.375f, 0.5f}, {0.5f, 0.125f}, {0.625f, 2}, {0.75f, 1.5f}, {0.875f, 0.75f}, {1, 0.0625f}};
static const CURVE down = {fall, 4};
static const CURVE up = {rise, 2};
static const CURVE many = {steps, 9};

static void curves(void) {
    static const float far[] = {0, 0.0625f, 0.25f, 0.5f, 0.75f, 1, 1.25f, 1.5f, 2, 3, 5, 7.5f, 10, 20, 100, 1000};
    static const float scalers[] = {1, 2, 10};
    DWORD s;
    DWORD i;
    speakers(0x3F, 343.5f);
    for (s = 0; s < 3; s++) {
        reset();
        emitter.scaler = scalers[s];
        put("scaler");
        number((int)scalers[s]);
        put("\r\n");
        for (i = 0; i < sizeof far / 4; i++) {
            at("far", 0, 0, far[i], 0x7D);
            at("far.lfe", 0, 0, far[i], 0x2007D);
        }
        emitter.volume = &down;
        emitter.lfe = &up;
        emitter.lpf_direct = &down;
        emitter.lpf_reverb = &up;
        emitter.reverb = &down;
        for (i = 0; i < sizeof far / 4; i++) {
            at("curve", far[i], 0, 0, 0x2007D);
        }
        emitter.volume = emitter.lpf_reverb = &many;
        for (i = 0; i < sizeof far / 4; i++) {
            at("curve.many", far[i], 0, 0, 0x2007D);
        }
    }
}

static void cones(void) {
    int x;
    static const CONE cone[] = {{PI / 2, PI, 1, 0.25f, 1, 0.5f, 0.75f, 1}, {0, 0, 0.5f, 2, 0.25f, 0.75f, 1, 0.5f}, {2 * PI, 2 * PI, 0.5f, 2, 0.25f, 0.75f, 1, 0.5f}, {0, 2 * PI, 2, 0, 1, 0, 0, 2}, {PI / 4, PI / 4, 1, 0, 1, 0, 1, 0}};
    DWORD i;
    speakers(3, 343.5f);
    for (i = 0; i < 5; i++) {
        reset();
        put("cone");
        number((int)i);
        put("\r\n");
        emitter.scaler = 8;
        emitter.cone = &cone[i];
        grid("cone.emitter", 1, 2, 0, 0x7D);
        sums_of("emitter", 3, 1, 0, 0x7D);
        for (x = -3; x <= 3; x++) {
            at("emitter.row", (float)x, 0, -3, 0x7D);
        }
        listener.cone = &cone[(i + 1) % 5];
        sums_of("both", 2, 1, 0, 0x7D);
        emitter.cone = NULL;
        listener.cone = &cone[i];
        grid("cone.listener", 1, 2, 0, 0x7D);
        sums_of("listener", 3, 1, 0, 0x7D);
    }
}

static void dopplers(void) {
    static const float runs[] = {0, 1, -1, 10, -10, 100, -100, 343, -343, 343.5f, -343.5f, 1000, -1000};
    static const float scalers[] = {0, 1, 2, 0.5f, 16};
    DWORD i;
    DWORD a;
    DWORD b;
    speakers(3, 343.5f);
    for (i = 0; i < 5; i++) {
        reset();
        emitter.doppler = scalers[i];
        place(i < 3 ? 5 : 3, 0, i < 3 ? 0 : 4);
        put("doppler");
        hex(((const DWORD *)scalers)[i]);
        put("\r\n");
        for (a = 0; a < 13; a++) {
            emitter.velocity.x = runs[a];
            emitter.velocity.z = 2;
            listener.velocity.x = runs[(a * 5 + 1) % 13];
            put("run");
            ask(0x20);
            digest_begin();
            for (b = 0; b < 13; b++) {
                listener.velocity.x = runs[b];
                ask(0x20);
            }
            digest = 0;
            put("runs");
            number((int)(runs[a] * 2));
            digests();
        }
    }
}

static void channels(void) {
    static const float angles[] = {7 * PI / 4, PI / 4, 0, 2 * PI, 5 * PI / 4, 3 * PI / 4};
    static const DWORD to[] = {3, 0x33, 0x3F, 0x63F, 4};
    static const DWORD from[] = {1, 2, 4, 6};
    DWORD t;
    DWORD f;
    for (t = 0; t < 5; t++) {
        speakers(to[t], 343.5f);
        for (f = 0; f < 4; f++) {
            reset();
            put("channels");
            hex(to[t]);
            number((int)from[f]);
            put("\r\n");
            emitter.channels = from[f];
            emitter.azimuths = angles;
            emitter.scaler = 4;
            at("multi", 1, 0, 2, 1);
            sums_of("multi", 2, 1, 0, 1);
            emitter.lfe = &up;
            /* x64 の DLL は、低音の話者の無い配置に REDIRECT_TO_LFE を渡すと落ちる。 */
            if (sizeof(void *) == 4 || (to[t] & 8) != 0) {
                at("multi.lfe", 1, 0, 2, 0x20001);
                sums_of("multi.lfe", 1, 2, 0, 0x20001);
            }
            emitter.channel_radius = 0;
            sums_of("multi.point", 1, 2, 0, 1);
            emitter.channel_radius = 3;
            emitter.front.x = 0.6f;
            emitter.front.z = 0.8f;
            at("multi.turned", 1, 1, 2, 1);
            sums_of("multi.turned", 1, 2, 1, 1);
            emitter.inner_radius = 3;
            emitter.inner_angle = PI / 4;
            sums_of("multi.inner", 1, 2, 0, 1);
        }
    }
}

static void turned(void) {
    static const V fronts[] = {{0, 0, -1}, {1, 0, 0}, {0.6f, 0, 0.8f}, {0, 1, 0}, {0, 0.6f, 0.8f}, {0.6f, 0.8f, 0}};
    static const V tops[] = {{0, 1, 0}, {0, 1, 0}, {0, 1, 0}, {0, 0, -1}, {0, 0.8f, -0.6f}, {0, 0, 1}};
    static const DWORD to[] = {3, 0x33, 0x63F};
    DWORD t;
    DWORD i;
    for (t = 0; t < 3; t++) {
        speakers(to[t], 343.5f);
        for (i = 0; i < 6; i++) {
            reset();
            put("turned");
            hex(to[t]);
            number((int)i);
            put("\r\n");
            emitter.scaler = 100;
            listener.front = fronts[i];
            listener.top = tops[i];
            emitter.front = fronts[5 - i];
            emitter.top = tops[5 - i];
            at("turn", 2, 1, 1, 0x7D);
            sums_of("turn", 2, 1, 1, 0x7D);
            listener.position.x = 0.5f;
            listener.position.y = -3;
            listener.velocity.x = 20;
            emitter.velocity.y = 30;
            at("turn.moved", 1, 1, 0, 0x7D);
            sums_of("turn.moved", 1, 1, 1, 0x7D);
        }
    }
}

/* 旗を一つずつ。1u << 1 は遅れ。 */
static void flags_of(void) {
    DWORD i;
    speakers(0x3F, 343.5f);
    delays = 1;
    for (i = 0; i < 21; i++) {
        reset();
        put("flag");
        hex(1u << i);
        at("", 1, 0, 1, 1u << i);
    }
    speakers(3, 343.5f);
    reset();
    grid("delay", 3, 1, 0, 3);
    delays = 0;
}

/* x87 の例外の旗と積み重ねの頭と、MXCSR の旗。 */
static DWORD raised(void) {
    DWORD state = 0;
    DWORD mxcsr = 0;
    __asm__ volatile("fnstsw %0" : "=m"(state));
    __asm__ volatile("stmxcsr %0" : "=m"(mxcsr));
    return (state & 0x387Fu) << 8 | (mxcsr & 0x3Fu);
}

static void clear(void) {
    DWORD mxcsr = 0x1F80;
    unsigned short control = 0x027F;
    __asm__ volatile("fninit");
    __asm__ volatile("fldcw %0" : : "m"(control));
    __asm__ volatile("ldmxcsr %0" : : "m"(mxcsr));
}

/* 計算の後に残る数の誤りの旗。 */
static void exceptions(void) {
    static const DWORD kinds[] = {1, 0x7D, 0x10001, 0x20001, 0x40, 0x20, 4};
    static const V places[] = {{0, 0, 0}, {0, 0, 1}, {1, 0, 0}, {0, 0, -4}, {3, 0, 4}, {1, 1, 1}, {-2, 0.5f, 1}, {1e-20f, 0, 0}, {1e25f, 0, 0}};
    static DWORD matrix[BEFORE + CELLS];
    SETTINGS settings;
    DWORD i;
    DWORD p;
    int k;
    reset();
    speakers(0x3F, 343.5f);
    listener.velocity.x = 3;
    for (i = 0; i < sizeof kinds / 4; i++) {
        for (p = 0; p < sizeof places / sizeof places[0]; p++) {
            emitter.position = places[p];
            put("raised");
            hex(kinds[i]);
            number((int)p);
            for (k = 0; k < 2; k++) {
                DWORD seen;
                settings.matrix = &matrix[BEFORE];
                settings.delays = NULL;
                settings.from = 1;
                settings.to = outputs;
                clear();
                calculate[k](handles[k], &listener, &emitter, kinds[i], &settings);
                seen = raised();
                hex(seen);
            }
            put("\r\n");
        }
    }
    clear();
}

void __cdecl entry(void) {
    begin("x3dscene");
    curves();
    cones();
    dopplers();
    channels();
    turned();
    flags_of();
    exceptions();
    finish("x3dscene");
}
