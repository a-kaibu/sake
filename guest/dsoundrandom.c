/*
 * DirectSound のバッファへ、乱数の呼び出しの列を当てる。
 *
 * バッファ (二次と一次) を作り、複製し、参照を増やして手放し、鳴らして止め、位置・音量・左右・周波数・形式を変え、領域をロックする。
 * 一回ごとに、答えと、持っている全てのバッファの参照の数・状態・値を書く。鳴らすのは繰り返し (DSBPLAY_LOOPING) だけで、
 * 一度でも鳴らしたバッファの再生位置は、位置を置き直すまで書かない (時刻で変わる)。列は決まった種から作る。
 */
#define OUT_HELD 4096
#include "out.h"
#include "user.h"
#include "ddraw.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

enum { SLOTS = 4, STEPS = 80 };
enum { CREATE, DUPLICATE, ADDREF, RELEASE, PLAY, STOP, SETPOS, VOLUME, PAN, FREQUENCY, FORMAT, LOCK, RESTORE, INITIALIZE, ACTS };

/* 一手。`slot` は呼ぶバッファ、`other` は複製の行き先、`value` と `more` は引数を選ぶ番号。 */
typedef struct {
    DWORD act, slot, other, value, more, channels, bits;
} OP;

#include "sequence.h"

typedef HRESULT(WINAPI *DSCREATE)(const void *guid, void **out_, void *outer);
typedef HRESULT(WINAPI *COOP)(void *self, HWND hwnd, DWORD level);
typedef HRESULT(WINAPI *CSB)(void *self, void *desc, void **out_, void *outer);
typedef HRESULT(WINAPI *DUPF)(void *self, void *buf, void **out_);
typedef DWORD(WINAPI *COUNT)(void *self);
typedef HRESULT(WINAPI *NOARG)(void *self);
typedef HRESULT(WINAPI *ONEARG)(void *self, DWORD value);
typedef HRESULT(WINAPI *TWOARG)(void *self, DWORD *first, DWORD *second);
typedef HRESULT(WINAPI *GET)(void *self, void *value);
typedef HRESULT(WINAPI *PLAY3)(void *self, DWORD reserved, DWORD priority, DWORD flags);
typedef HRESULT(WINAPI *LOCKF)(void *self, DWORD off, DWORD bytes, void **p1, DWORD *b1, void **p2, DWORD *b2, DWORD flags);
typedef HRESULT(WINAPI *UNLOCKF)(void *self, void *p1, DWORD b1, void *p2, DWORD b2);
typedef HRESULT(WINAPI *INIT)(void *self, void *ds, void *desc);

#define AT(type, object, slot_) ((type)(*(void ***)(object))[slot_])

/* 持っているバッファ。`held` はこのゲストの参照の数、`moved` は再生位置が時刻で決まる。 */
typedef struct {
    void *object;
    DWORD held;
    BOOL moved;
} SLOT;

static void *device;
static SLOT slots[SLOTS];

static void set_word(void *bytes, DWORD at, DWORD value) {
    *(WORD *)((BYTE *)bytes + at) = (WORD)value;
}
static void set_dword(void *bytes, DWORD at, DWORD value) {
    *(DWORD *)((BYTE *)bytes + at) = value;
}
static DWORD get_dword(const void *bytes, DWORD at) {
    return *(const DWORD *)((const BYTE *)bytes + at);
}

static void waveformat(BYTE *wfx, DWORD channels, DWORD rate, DWORD bits) {
    DWORD align = channels * bits / 8;
    set_word(wfx, 0, 1);
    set_word(wfx, 2, channels);
    set_dword(wfx, 4, rate);
    set_dword(wfx, 8, rate * align);
    set_word(wfx, 12, align);
    set_word(wfx, 14, bits);
    set_word(wfx, 16, 0);
}

/* 先頭の 0 を省いた 16 進。記録を小さくする。 */
static void say(const char *what, DWORD value) {
    static const char digits[] = "0123456789abcdef";
    char text[9];
    DWORD length_ = 0, shift;
    put(what);
    for (shift = 28; shift > 0 && (value >> shift) == 0; shift -= 4) {
    }
    for (;; shift -= 4) {
        text[length_++] = digits[(value >> shift) & 15];
        if (shift == 0) {
            break;
        }
    }
    text[length_] = 0;
    put(text);
}

static void plan(OP *op) {
    DWORD pick = roll(32);
    op->act = pick < 6 ? CREATE : pick < 9 ? DUPLICATE : pick < 11 ? ADDREF : pick < 15 ? RELEASE : pick < 18 ? PLAY : pick < 20 ? STOP
        : pick < 22 ? SETPOS : pick < 23 ? VOLUME : pick < 24 ? PAN : pick < 25 ? FREQUENCY : pick < 27 ? FORMAT : pick < 30 ? LOCK
        : pick < 31 ? RESTORE : INITIALIZE;
    op->slot = roll(SLOTS);
    op->other = roll(SLOTS);
    op->value = roll(12);
    op->more = roll(12);
    op->channels = 1 + roll(2);
    op->bits = roll(2) == 0 ? 8 : 16;
}

static void drop_slot(SLOT *slot) {
    while (slot->held != 0) {
        AT(COUNT, slot->object, 2)(slot->object);
        slot->held--;
    }
    slot->object = NULL;
}

static void create(const OP *op) {
    /* DSBCAPS: 一次 1、周波数 0x20、左右 0x40、音量 0x80、位置の知らせ 0x100、全体の焦点 0x8000、位置の正確な値 0x10000。 */
    static const DWORD flags[12] = {0, 0x80, 0x40, 0x20, 0xE0, 0x8000, 0x180E0, 0x100, 0x10000, 1, 0x81, 0xE0};
    static const DWORD sizes[12] = {4, 1000, 4000, 4000, 4000, 1001, 65536, 0, 3, 1, 0x10000000, 44100};
    static const DWORD rates[4] = {8000, 22050, 44100, 48000};
    BYTE desc[36], wfx[18];
    DWORD i;
    SLOT *slot = &slots[op->slot];
    void *made = NULL;
    HRESULT hr;
    BOOL primary;
    drop_slot(slot);
    for (i = 0; i < sizeof desc; i++) {
        desc[i] = 0;
    }
    waveformat(wfx, op->channels, rates[op->other], op->bits);
    primary = flags[op->value] & 1;
    set_dword(desc, 0, 36);
    set_dword(desc, 4, flags[op->value]);
    set_dword(desc, 8, primary && op->more != 1 ? 0 : sizes[op->more]);
    set_dword(desc, 16, primary && op->more != 2 ? 0 : (DWORD)wfx);
    hr = AT(CSB, device, 3)(device, desc, &made, NULL);
    say(" =", (DWORD)hr);
    slot->object = made;
    slot->held = made != NULL;
    slot->moved = FALSE;
}

#define DSBLOCK_FROMWRITECURSOR_BIT 1

static void lock(const OP *op) {
    static const DWORD offsets[12] = {0, 0, 4, 100, 999, 1000, 3999, 4000, 4001, 65535, 0xFFFFFFFF, 2};
    static const DWORD lengths[12] = {4, 8, 1, 0, 100, 1000, 4000, 4001, 65536, 0xFFFFFFFF, 6, 3};
    static const DWORD lock_flags[12] = {0, 0, 0, 1, 2, 3, 4, 5, 6, 8, 0x80000000u, 0};
    SLOT *slot = &slots[op->slot];
    void *p1 = NULL, *p2 = NULL;
    DWORD b1 = 0, b2 = 0;
    DWORD flags = lock_flags[(op->value + op->other * 5) % 12];
    HRESULT hr = AT(LOCKF, slot->object, 11)(slot->object, offsets[op->value], lengths[op->more], &p1, &b1, &p2, &b2, flags);
    say(" flags ", flags);
    say(" =", (DWORD)hr);
    if (hr != 0) {
        return;
    }
    /* 書き込み位置からの錠は、二つの部分の長さと中身が経った時間で変わるので、長さの和だけを書く。 */
    if (flags & DSBLOCK_FROMWRITECURSOR_BIT) {
        say(" total ", b1 + b2);
        say(" unlock ", (DWORD)AT(UNLOCKF, slot->object, 19)(slot->object, p1, b1, p2, b2));
        return;
    }
    say(" first ", b1);
    say(" second ", b2);
    say(" wraps ", p2 != NULL);
    if (b1 >= 4) {
        say(" holds ", get_dword(p1, 0));
        set_dword(p1, 0, 0x01010101u * (op->channels + op->value * 4 + op->bits));
    }
    say(" unlock ", (DWORD)AT(UNLOCKF, slot->object, 19)(slot->object, p1, b1, p2, b2));
}

static void run(const OP *op) {
    static const char *const names[ACTS] = {"create", "duplicate", "addref", "release", "play", "stop", "setpos", "volume", "pan",
        "frequency", "format", "lock", "restore", "initialize"};
    static const DWORD positions[12] = {0, 4, 2, 1, 999, 1000, 3999, 4000, 4002, 65536, 0xFFFFFFFF, 8};
    static const DWORD volumes[12] = {0, (DWORD)-1, (DWORD)-100, (DWORD)-9999, (DWORD)-10000, (DWORD)-10001, 1, 100, 10000, (DWORD)-600, 0x80000000u, (DWORD)-5000};
    static const DWORD pans[12] = {0, (DWORD)-1, 1, (DWORD)-10000, 10000, (DWORD)-10001, 10001, 600, (DWORD)-600, 0x80000000u, 0x7FFFFFFF, 5000};
    static const DWORD frequencies[12] = {0, 99, 100, 8000, 44100, 100000, 100001, 200000, 200001, 1, 0xFFFFFFFF, 22050};
    SLOT *slot = &slots[op->slot];
    BYTE wfx[18], desc[36];
    DWORD i;
    put(names[op->act]);
    say(" ", op->slot);
    say(" ", op->value);
    say(" ", op->more);
    if (op->act == CREATE) {
        create(op);
        return;
    }
    if (slot->object == NULL) {
        put(" -");
        return;
    }
    switch (op->act) {
    case DUPLICATE: {
        SLOT *to = &slots[op->other];
        void *made = NULL;
        HRESULT hr = AT(DUPF, device, 5)(device, slot->object, &made);
        say(" =", (DWORD)hr);
        if (made != NULL) {
            drop_slot(to);
            to->object = made;
            to->held = 1;
            to->moved = FALSE;
        }
        break;
    }
    case ADDREF:
        if (slot->held < 3) {
            say(" =", AT(COUNT, slot->object, 1)(slot->object));
            slot->held++;
        }
        break;
    case RELEASE:
        say(" =", AT(COUNT, slot->object, 2)(slot->object));
        if (--slot->held == 0) {
            slot->object = NULL;
        }
        break;
    case PLAY: {
        static const DWORD reserved[12] = {0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0};
        static const DWORD priority[12] = {0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0};
        static const DWORD more[12] = {1, 1, 1, 1, 1, 1, 1, 1, 1, 3, 5, 0x21};
        HRESULT hr = AT(PLAY3, slot->object, 12)(slot->object, reserved[op->value], priority[op->value], more[op->more]);
        say(" =", (DWORD)hr);
        if (hr == 0) {
            slot->moved = TRUE;
        }
        break;
    }
    case STOP:
        say(" =", (DWORD)AT(NOARG, slot->object, 18)(slot->object));
        break;
    case SETPOS: {
        DWORD status = 0;
        HRESULT hr = AT(ONEARG, slot->object, 13)(slot->object, positions[op->value]);
        say(" =", (DWORD)hr);
        AT(GET, slot->object, 9)(slot->object, &status);
        if (hr == 0 && (status & 1) == 0) {
            slot->moved = FALSE;
        }
        break;
    }
    case VOLUME:
        say(" =", (DWORD)AT(ONEARG, slot->object, 15)(slot->object, volumes[op->value]));
        break;
    case PAN:
        say(" =", (DWORD)AT(ONEARG, slot->object, 16)(slot->object, pans[op->value]));
        break;
    case FREQUENCY:
        say(" =", (DWORD)AT(ONEARG, slot->object, 17)(slot->object, frequencies[op->value]));
        break;
    case FORMAT:
        waveformat(wfx, op->channels, op->value < 6 ? 22050 : 44100, op->bits);
        say(" =", (DWORD)AT(GET, slot->object, 14)(slot->object, wfx));
        break;
    case LOCK:
        lock(op);
        break;
    case RESTORE:
        say(" =", (DWORD)AT(NOARG, slot->object, 20)(slot->object));
        break;
    case INITIALIZE:
        for (i = 0; i < sizeof desc; i++) {
            desc[i] = 0;
        }
        set_dword(desc, 0, 36);
        say(" =", (DWORD)AT(INIT, slot->object, 10)(slot->object, device, desc));
        break;
    default:
        break;
    }
}

static void all(void) {
    DWORD i;
    for (i = 0; i < SLOTS; i++) {
        SLOT *slot = &slots[i];
        DWORD value, other, written;
        BYTE wfx[18], caps[20];
        HRESULT hr;
        put(" |");
        if (slot->object == NULL) {
            put(" -");
            continue;
        }
        value = AT(COUNT, slot->object, 1)(slot->object);
        say(" r", AT(COUNT, slot->object, 2)(slot->object));
        say("/", value);
        value = 0x55555555;
        hr = AT(GET, slot->object, 9)(slot->object, &value);
        say(" s", hr == 0 ? value : (DWORD)hr);
        hr = AT(GET, slot->object, 6)(slot->object, &value);
        say(" v", hr == 0 ? value : (DWORD)hr);
        hr = AT(GET, slot->object, 7)(slot->object, &value);
        say(" p", hr == 0 ? value : (DWORD)hr);
        hr = AT(GET, slot->object, 8)(slot->object, &value);
        say(" f", hr == 0 ? value : (DWORD)hr);
        if (!slot->moved) {
            value = 0x55555555;
            other = 0x55555555;
            hr = AT(TWOARG, slot->object, 4)(slot->object, &value, &other);
            say(" at", hr == 0 ? value : (DWORD)hr);
            say("/", hr == 0 ? other : 0);
        }
        for (written = 0; written < sizeof wfx; written++) {
            wfx[written] = 0;
        }
        written = 0;
        hr = ((HRESULT(WINAPI *)(void *, void *, DWORD, DWORD *))(*(void ***)slot->object)[5])(slot->object, wfx, sizeof wfx, &written);
        say(" w", hr == 0 ? get_dword(wfx, 4) : (DWORD)hr);
        for (written = 0; written < sizeof caps; written++) {
            caps[written] = 0;
        }
        set_dword(caps, 0, sizeof caps);
        hr = AT(GET, slot->object, 3)(slot->object, caps);
        say(" c", hr == 0 ? get_dword(caps, 4) : (DWORD)hr);
        say("/", get_dword(caps, 8));
    }
    put("\r\n");
}

static void fresh(void) {
    DWORD i;
    for (i = 0; i < SLOTS; i++) {
        slots[i].object = NULL;
        slots[i].held = 0;
        slots[i].moved = FALSE;
    }
}

static void drop(void) {
    DWORD i;
    for (i = 0; i < SLOTS; i++) {
        drop_slot(&slots[i]);
    }
}

/* 錠を外さないまま重ねる。 */
static void *held_buffer;
static BYTE *held_base;
static BYTE *keep[2];
static DWORD keep_size[2];

static void grab(const char *name, DWORD at, DWORD bytes, BOOL wrapped, DWORD flags, BOOL hold_) {
    BYTE *p1 = NULL, *p2 = NULL;
    DWORD b1 = 0, b2 = 0;
    HRESULT hr;
    put(name);
    SetLastError(0x4d2);
    hr = AT(LOCKF, held_buffer, 11)(held_buffer, at, bytes, (void **)&p1, &b1, wrapped ? (void **)&p2 : NULL, wrapped ? &b2 : NULL, flags);
    say(" ", (DWORD)hr);
    if (GetLastError() != 0x4d2) {
        say(" error ", GetLastError());
    }
    if (hr == 0) {
        say(" at ", (DWORD)(p1 - held_base));
        say("+", b1);
        say("+", b2);
        if (hold_) {
            keep[0] = p1;
            keep_size[0] = b1;
            keep[1] = p2;
            keep_size[1] = b2;
        } else {
            say(" unlock ", (DWORD)AT(UNLOCKF, held_buffer, 19)(held_buffer, p1, b1, p2, b2));
        }
    }
    put("\r\n");
    put_held();
}

static void give(const char *name, BYTE *p1, DWORD b1, BYTE *p2, DWORD b2) {
    put(name);
    say(" ", (DWORD)AT(UNLOCKF, held_buffer, 19)(held_buffer, p1, b1, p2, b2));
    put("\r\n");
    put_held();
}

/* Play の引数の組み合わせ。普通・位置を後で決める (DSBCAPS_LOCDEFER)・ソフトウェア・一次の各バッファに当てる。 */
static void play_matrix(void) {
    static const DWORD kinds[4] = {0, 0x40000, 0x8, 1};
    static const DWORD priorities[3] = {0, 1, 0xFFFFFFFF};
    static const DWORD flags[14] = {0, 1, 2, 3, 4, 5, 8, 9, 0x10, 0x20, 0x21, 0x40, 0x80, 0x80000000u};
    DWORD k, p, f, i;
    BYTE desc[36], wfx[18];
    for (k = 0; k < 4; k++) {
        void *made = NULL;
        for (i = 0; i < sizeof desc; i++) {
            desc[i] = 0;
        }
        waveformat(wfx, 1, 22050, 16);
        set_dword(desc, 0, 36);
        set_dword(desc, 4, kinds[k]);
        set_dword(desc, 8, kinds[k] == 1 ? 0 : 4000);
        set_dword(desc, 16, kinds[k] == 1 ? 0 : (DWORD)wfx);
        say("matrix ", kinds[k]);
        say(" =", (DWORD)AT(CSB, device, 3)(device, desc, &made, NULL));
        put("\r\n");
        put_held();
        if (made == NULL) {
            continue;
        }
        for (p = 0; p < 3; p++) {
            say(" priority ", priorities[p]);
            for (f = 0; f < 14; f++) {
                say(" ", (DWORD)AT(PLAY3, made, 12)(made, 0, priorities[p], flags[f]));
                AT(NOARG, made, 18)(made);
            }
            put("\r\n");
            put_held();
        }
        AT(COUNT, made, 2)(made);
    }
}

/* Lock の旗・位置・長さの組み合わせ。バッファの旗ごとに、止めた時と繰り返し鳴らしている時に当てる。 */
static void lock_matrix(void) {
    static const DWORD kinds[4] = {0, 0xE0, 0x10000, 0x8000};
    static const DWORD offsets[4] = {0, 8, 4000, 4001};
    static const DWORD lengths[4] = {0, 4, 4000, 4001};
    DWORD k, playing, flags, o, l, i;
    BYTE desc[36], wfx[18];
    for (k = 0; k < 4; k++) {
        for (playing = 0; playing < 3; playing++) {
            void *made = NULL;
            BYTE *base = NULL, *second = NULL;
            DWORD size = 0, rest = 0;
            for (i = 0; i < sizeof desc; i++) {
                desc[i] = 0;
            }
            waveformat(wfx, 1, 22050, 16);
            set_dword(desc, 0, 36);
            set_dword(desc, 4, kinds[k]);
            set_dword(desc, 8, 4000);
            set_dword(desc, 16, (DWORD)wfx);
            AT(CSB, device, 3)(device, desc, &made, NULL);
            if (made == NULL) {
                continue;
            }
            AT(LOCKF, made, 11)(made, 0, 4000, (void **)&base, &size, (void **)&second, &rest, 0);
            AT(UNLOCKF, made, 19)(made, base, size, second, rest);
            if (playing == 1) {
                AT(PLAY3, made, 12)(made, 0, 0, 1);
            }
            if (playing == 2) {
                AT(ONEARG, made, 13)(made, 100);
            }
            say("locks ", kinds[k]);
            say(" ", playing);
            put("\r\n");
            put_held();
            for (flags = 0; flags < 6; flags++) {
                say("flags ", flags);
                for (o = 0; o < 4; o++) {
                    for (l = 0; l < 4; l++) {
                        BYTE *p1 = NULL, *p2 = NULL;
                        DWORD b1 = 0, b2 = 0;
                        HRESULT hr;
                        SetLastError(0x4d2);
                        hr = AT(LOCKF, made, 11)(made, offsets[o], lengths[l], (void **)&p1, &b1, (void **)&p2, &b2, flags);
                        if (hr != 0) {
                            say(" e", GetLastError() == 0x4d2 ? (DWORD)hr & 0xFFFF : GetLastError());
                            continue;
                        }
                        if (playing == 1 && (flags & 1) != 0) {
                            put(" ok");
                        } else {
                            say(" ", (DWORD)(p1 - base));
                            say("+", b1);
                            say("+", b2);
                        }
                        AT(UNLOCKF, made, 19)(made, p1, b1, p2, b2);
                    }
                }
                put("\r\n");
                put_held();
            }
            AT(NOARG, made, 18)(made);
            AT(COUNT, made, 2)(made);
        }
    }
}

static void overlap(void) {
    BYTE desc[36], wfx[18];
    BYTE *second = NULL;
    DWORD i, size = 0, rest = 0;
    for (i = 0; i < sizeof desc; i++) {
        desc[i] = 0;
    }
    waveformat(wfx, 1, 22050, 16);
    set_dword(desc, 0, 36);
    set_dword(desc, 8, 4000);
    set_dword(desc, 16, (DWORD)wfx);
    AT(CSB, device, 3)(device, desc, &held_buffer, NULL);
    AT(LOCKF, held_buffer, 11)(held_buffer, 0, 4000, (void **)&held_base, &size, (void **)&second, &rest, 0);
    AT(UNLOCKF, held_buffer, 19)(held_buffer, held_base, size, second, rest);
    grab("a.hold", 0, 100, TRUE, 0, TRUE);
    grab("a.same", 0, 100, TRUE, 0, FALSE);
    grab("a.inside", 50, 10, TRUE, 0, FALSE);
    grab("a.after", 100, 10, TRUE, 0, FALSE);
    grab("a.across", 3990, 20, TRUE, 0, FALSE);
    grab("a.tail", 3990, 10, TRUE, 0, FALSE);
    grab("a.entire", 100, 0, TRUE, 2, FALSE);
    grab("a.cursor", 100, 10, TRUE, 1, FALSE);
    give("a.wrong_pointer", keep[0] + 2, keep_size[0], NULL, 0);
    give("a.short", keep[0], 50, NULL, 0);
    grab("a.after_short.first", 0, 10, TRUE, 0, FALSE);
    grab("a.after_short.rest", 60, 10, TRUE, 0, FALSE);
    give("a.again", keep[0], keep_size[0], NULL, 0);
    give("a.twice", keep[0], keep_size[0], NULL, 0);
    grab("a.free", 0, 100, TRUE, 0, FALSE);
    grab("b.hold", 3900, 200, FALSE, 0, TRUE);
    grab("b.head", 0, 10, TRUE, 0, FALSE);
    grab("b.tail", 3900, 10, TRUE, 0, FALSE);
    give("b.unlock", keep[0], keep_size[0], NULL, 0);
    grab("b.head_after", 0, 10, TRUE, 0, FALSE);
    grab("b.tail_after", 3900, 10, TRUE, 0, FALSE);
    grab("b.entire", 0, 0, TRUE, 2, FALSE);
    grab("c.hold1", 0, 10, TRUE, 0, TRUE);
    grab("c.hold2", 20, 10, TRUE, 0, TRUE);
    grab("c.between", 10, 10, TRUE, 0, FALSE);
    grab("c.both", 5, 20, TRUE, 0, FALSE);
    AT(COUNT, held_buffer, 2)(held_buffer);
}

/* 折り返す錠を二つめの出力先なしで取った後に、どこが錠されたままか。 */
static void wrapped(void) {
    static const DWORD sizes[4] = {0x100, 4000, 4000, 0x100};
    static const DWORD widths[4] = {8, 16, 8, 16};
    DWORD k, i;
    for (k = 0; k < 4; k++) {
        BYTE desc[36], wfx[18];
        BYTE *second = NULL, *p1;
        DWORD size = 0, rest = 0, b1, n = sizes[k];
        HRESULT hr;
        for (i = 0; i < sizeof desc; i++) {
            desc[i] = 0;
        }
        waveformat(wfx, 1, 22050, widths[k]);
        set_dword(desc, 0, 36);
        set_dword(desc, 8, n);
        set_dword(desc, 16, (DWORD)wfx);
        AT(CSB, device, 3)(device, desc, &held_buffer, NULL);
        say("wrapped ", n);
        say(" ", widths[k]);
        put("\r\n");
        put_held();
        AT(LOCKF, held_buffer, 11)(held_buffer, 0, n, (void **)&held_base, &size, (void **)&second, &rest, 0);
        AT(UNLOCKF, held_buffer, 19)(held_buffer, held_base, size, second, rest);
        grab("w.entire.zero", 0, 0, TRUE, 2, FALSE);
        p1 = NULL;
        b1 = 0;
        hr = AT(LOCKF, held_buffer, 11)(held_buffer, n - 0x40, 0x80, (void **)&p1, &b1, NULL, NULL, 0);
        say("w.lock ", (DWORD)hr);
        say(" ", b1);
        put("\r\n");
        put_held();
        grab("w.second", 0, 4, TRUE, 0, FALSE);
        grab("w.first", n - 0x40, 4, TRUE, 0, FALSE);
        if (hr == 0) {
            give("w.unlock", p1, b1, NULL, 0);
        }
        grab("w.second_after", 0, 4, TRUE, 0, FALSE);
        grab("w.first_after", n - 0x40, 4, TRUE, 0, FALSE);
        grab("w.entire", 0, 0, TRUE, 2, FALSE);
        give("w.rest", held_base, 0x40, NULL, 0);
        grab("w.second_last", 0, 4, TRUE, 0, FALSE);
        AT(COUNT, held_buffer, 2)(held_buffer);
    }
}

/* 書き込み位置からの錠が最後のエラーを変える時と、複製の間の錠。 */
/* 書き込み位置からの錠が、重なって断られる時の最後のエラー。 */
static void first_cursor(const char *name) {
    static const DWORD sizes[2] = {0x100, 4000};
    static const DWORD widths[2] = {8, 16};
    DWORD k, i, round;
    put(name);
    put("\r\n");
    for (k = 0; k < 2; k++) {
        for (round = 0; round < 2; round++) {
            BYTE desc[36], wfx[18];
            BYTE *second = NULL, *p1 = NULL;
            DWORD size = 0, rest = 0, b1 = 0, n = sizes[k];
            for (i = 0; i < sizeof desc; i++) {
                desc[i] = 0;
            }
            waveformat(wfx, 1, 22050, widths[k]);
            set_dword(desc, 0, 36);
            set_dword(desc, 8, n);
            set_dword(desc, 16, (DWORD)wfx);
            AT(CSB, device, 3)(device, desc, &held_buffer, NULL);
            AT(LOCKF, held_buffer, 11)(held_buffer, 0, n, (void **)&held_base, &size, (void **)&second, &rest, 0);
            AT(UNLOCKF, held_buffer, 19)(held_buffer, held_base, size, second, rest);
        grab("w.entire.zero", 0, 0, TRUE, 2, FALSE);
            if (round == 0) {
                AT(LOCKF, held_buffer, 11)(held_buffer, n - 0x40, 0x80, (void **)&p1, &b1, NULL, NULL, 0);
                AT(UNLOCKF, held_buffer, 19)(held_buffer, p1, b1, NULL, 0);
            } else {
                grab("f.hold", 0, 0x20, TRUE, 0, TRUE);
            }
            grab("f.entire", 0, 0, TRUE, 2, FALSE);
            grab("f.cursor", 0x40, 0x10, TRUE, 1, FALSE);
            grab("f.cursor_again", 0x40, 0x10, TRUE, 1, FALSE);
            grab("f.both", 0, 0, TRUE, 3, FALSE);
            grab("f.plain", 0, 0x10, TRUE, 0, FALSE);
            AT(COUNT, held_buffer, 2)(held_buffer);
        }
    }
}

static void cursor_error(DSCREATE make, HWND window) {
    DWORD k, i;
    for (k = 0; k < 3; k++) {
        BYTE desc[36], wfx[18];
        BYTE *second = NULL;
        DWORD size = 0, rest = 0;
        void *other = NULL, *original, *twin = NULL;
        say("device ", k);
        say(" ", (DWORD)make(NULL, &other, NULL));
        say(" ", (DWORD)AT(COOP, other, 6)(other, window, 2));
        put("\r\n");
        put_held();
        for (i = 0; i < sizeof desc; i++) {
            desc[i] = 0;
        }
        waveformat(wfx, 1, 22050, 16);
        set_dword(desc, 0, 36);
        set_dword(desc, 8, 4000);
        set_dword(desc, 16, (DWORD)wfx);
        AT(CSB, other, 3)(other, desc, &held_buffer, NULL);
        AT(LOCKF, held_buffer, 11)(held_buffer, 0, 4000, (void **)&held_base, &size, (void **)&second, &rest, 0);
        AT(UNLOCKF, held_buffer, 19)(held_buffer, held_base, size, second, rest);
        grab("w.entire.zero", 0, 0, TRUE, 2, FALSE);
        if (k == 0) {
            grab("e.success", 0, 4, TRUE, 1, FALSE);
            grab("e.success_again", 0, 4, TRUE, 1, FALSE);
        }
        grab("e.hold", 0, 100, TRUE, 0, TRUE);
        if (k == 2) {
            grab("e.zero", 0, 0, TRUE, 1, FALSE);
            grab("e.plain", 0, 4, TRUE, 0, FALSE);
        }
        grab("e.overlap", 0, 4, TRUE, 1, FALSE);
        grab("e.overlap_again", 0, 4, TRUE, 1, FALSE);
        give("e.unlock", keep[0], keep_size[0], NULL, 0);
        original = held_buffer;
        say("e.duplicate ", (DWORD)AT(DUPF, other, 5)(other, original, &twin));
        put("\r\n");
        put_held();
        grab("d.original", 0, 100, TRUE, 0, TRUE);
        held_buffer = twin;
        grab("d.twin_same", 0, 4, TRUE, 0, FALSE);
        give("d.twin_unlock", keep[0], keep_size[0], NULL, 0);
        held_buffer = original;
        grab("d.after", 0, 4, TRUE, 0, FALSE);
        give("d.both_null", NULL, 0, NULL, 0);
        grab("d.pair", 3900, 200, TRUE, 0, TRUE);
        give("d.second_only", keep[1], keep_size[1], NULL, 0);
        grab("d.head_free", 0, 4, TRUE, 0, FALSE);
        grab("d.tail_held", 3900, 4, TRUE, 0, FALSE);
        give("d.wrong_second", keep[0], keep_size[0], held_base + 8, 4);
        grab("d.tail_after", 3900, 4, TRUE, 0, FALSE);
        grab("d.head_after_wrong", 0, 4, TRUE, 0, FALSE);
        give("d.first_again", keep[0], keep_size[0], NULL, 0);
        AT(COUNT, twin, 2)(twin);
        AT(COUNT, original, 2)(original);
        AT(COUNT, other, 2)(other);
    }
}

/* 一次バッファの音量と左右は、置いた値がそのまま返るとは限らない。 */
static void primary_levels(void) {
    static const DWORD volumes[24] = {0, (DWORD)-1, (DWORD)-5, (DWORD)-10, (DWORD)-50, (DWORD)-99, (DWORD)-100, (DWORD)-101, (DWORD)-600, (DWORD)-1000,
        (DWORD)-2000, (DWORD)-3000, (DWORD)-4000, (DWORD)-5000, (DWORD)-6000, (DWORD)-7000, (DWORD)-8000, (DWORD)-9000, (DWORD)-9500,
        (DWORD)-9600, (DWORD)-9640, (DWORD)-9700, (DWORD)-9999, (DWORD)-10000};
    static const DWORD pans[12] = {0, 1, (DWORD)-1, 100, (DWORD)-100, 600, 2000, (DWORD)-5000, 9000, 9999, (DWORD)-10000, 10000};
    BYTE desc[36];
    DWORD i, value;
    void *made = NULL;
    for (i = 0; i < sizeof desc; i++) {
        desc[i] = 0;
    }
    set_dword(desc, 0, 36);
    set_dword(desc, 4, 0xC1);
    say("levels ", (DWORD)AT(CSB, device, 3)(device, desc, &made, NULL));
    put("\r\n");
    put_held();
    for (i = 0; i < 24; i++) {
        value = 0x55555555;
        say("volume ", volumes[i]);
        say(" ", (DWORD)AT(ONEARG, made, 15)(made, volumes[i]));
        AT(GET, made, 6)(made, &value);
        say(" ", value);
        put("\r\n");
        put_held();
    }
    AT(ONEARG, made, 15)(made, 0);
    for (i = 0; i < 12; i++) {
        value = 0x55555555;
        say("pan ", pans[i]);
        say(" ", (DWORD)AT(ONEARG, made, 16)(made, pans[i]));
        AT(GET, made, 7)(made, &value);
        say(" ", value);
        value = 0x55555555;
        AT(GET, made, 6)(made, &value);
        say(" ", value);
        put("\r\n");
        put_held();
    }
    AT(COUNT, made, 2)(made);
}

void entry(void) {
    WNDCLASSA wc;
    HWND window;
    HANDLE dsound;
    DSCREATE make;
    HINSTANCE instance;
    begin("dsoundrandom");
    instance = GetModuleHandleA(NULL);
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDsoundRandom";
    RegisterClassA(&wc);
    window = CreateWindowExA(0, "SakeDsoundRandom", "dsoundrandom", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    dsound = LoadLibraryA("dsound.dll");
    make = (DSCREATE)GetProcAddress(dsound, "DirectSoundCreate");
    say("create ", (DWORD)make(NULL, &device, NULL));
    say(" coop ", (DWORD)AT(COOP, device, 6)(device, window, 2));
    put("\r\n");
    put_held();
    first_cursor("early");
    play(20);
    play_matrix();
    lock_matrix();
    overlap();
    wrapped();
    cursor_error(make, window);
    first_cursor("late");
    primary_levels();
    finish("dsoundrandom");
}
