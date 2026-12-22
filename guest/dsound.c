/*
 * DirectSound の縦の測定: 作成の行列 (NULL・集約・IID)、協調レベル、GetCaps、
 * バッファの作成の行列 (一次・二次・形式・大きさ)、バッファの照会と操作。
 *
 * 出力には、実行のたびに変わる値 (アドレス、ハンドルの数値、再生位置の絶対値) を含めない。
 */
#include "out.h"
#include "user.h"
#include "ddraw.h"

/* --- IID --- */
static const GUID IID_UNKNOWN = {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}};
static const GUID IID_DS = {0x279afa83, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
static const GUID IID_DS8 = {0xc50a7e93, 0xf395, 0x4834, {0x9e, 0xf6, 0x7f, 0xa9, 0x9d, 0xe5, 0x09, 0x66}};
static const GUID IID_DSB = {0x279afa85, 0x4981, 0x11ce, {0xa5, 0x21, 0x00, 0x20, 0xaf, 0x0b, 0xe5, 0x60}};
/* IID_DSB8 = 6825a449-7524-4d82-920f-50e36ab3ab1e — バッファの QI で使う */
static const GUID IID_DSNOTIFY = {0xb0210783, 0x89cd, 0x11d0, {0xaf, 0x08, 0x00, 0xa0, 0xc9, 0x25, 0xcd, 0x16}};
static const GUID IID_BOGUS = {0xdeadbeef, 0x1234, 0x5678, {0x90, 0xab, 0xcd, 0xef, 0x01, 0x23, 0x45, 0x67}};

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef HRESULT(WINAPI *DSCREATE)(const void *guid, void **out, void *outer);
typedef HRESULT(WINAPI *DSENUM)(void *callback, void *ctx);
typedef HRESULT(WINAPI *QIFN)(void *self, const void *iid, void **out);
typedef DWORD(WINAPI *RELF)(void *self);
typedef DWORD(WINAPI *ADDF)(void *self);
typedef HRESULT(WINAPI *COOP)(void *self, HWND hwnd, DWORD level);
typedef HRESULT(WINAPI *GETCAPS)(void *self, void *caps);
typedef HRESULT(WINAPI *CSB)(void *self, void *desc, void **out, void *outer);
typedef HRESULT(WINAPI *PLAY)(void *self, DWORD r1, DWORD prio, DWORD flags);
typedef HRESULT(WINAPI *STOPF)(void *self);
typedef HRESULT(WINAPI *GETPOS)(void *self, DWORD *play, DWORD *write);
typedef HRESULT(WINAPI *SETPOS)(void *self, DWORD pos);
typedef HRESULT(WINAPI *GETSTATUS)(void *self, DWORD *status);
typedef HRESULT(WINAPI *GETFMT)(void *self, void *wfx, DWORD size, DWORD *written);
typedef HRESULT(WINAPI *SETVOL)(void *self, LONG vol);
typedef HRESULT(WINAPI *GETVOL)(void *self, LONG *vol);
typedef HRESULT(WINAPI *SETPAN)(void *self, LONG pan);
typedef HRESULT(WINAPI *GETPAN)(void *self, LONG *pan);
typedef HRESULT(WINAPI *SETFREQ)(void *self, DWORD freq);
typedef HRESULT(WINAPI *GETFREQ)(void *self, DWORD *freq);
typedef HRESULT(WINAPI *LOCKF)(void *self, DWORD off, DWORD bytes, void **p1, DWORD *b1, void **p2, DWORD *b2, DWORD flags);
typedef HRESULT(WINAPI *UNLOCKF)(void *self, void *p1, DWORD b1, void *p2, DWORD b2);
typedef HRESULT(WINAPI *GETBCAPS)(void *self, void *caps);
typedef HRESULT(WINAPI *NOARG)(void *self);
typedef HRESULT(WINAPI *ONEARG)(void *self, void *arg);
typedef HRESULT(WINAPI *TWOARG)(void *self, void *a, void *b);
typedef HRESULT(WINAPI *GETDWORD)(void *self, DWORD *out);
typedef HRESULT(WINAPI *SETDWORD)(void *self, DWORD value);
typedef HRESULT(WINAPI *DUPF)(void *self, void *buf, void **out);
typedef HRESULT(WINAPI *SNP)(void *self, DWORD count, void *positions);
IMPORT HANDLE WINAPI CreateEventA(void *attr, int manual, int initial, LPCSTR name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD millis);
IMPORT int WINAPI CloseHandle(HANDLE handle);
IMPORT void WINAPI Sleep(DWORD millis);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);
IMPORT int WINAPI SetEvent(HANDLE handle);

static HANDLE dsound;
static DSCREATE create;

static void poke16(void *bytes, DWORD at, DWORD value) {
    WORD *p = (WORD *)((BYTE *)bytes + at);
    *p = (WORD)value;
}

static void poke32(void *bytes, DWORD at, DWORD value) {
    DWORD *p = (DWORD *)((BYTE *)bytes + at);
    *p = value;
}

/* QueryInterface の行を書く。戻りは新しい参照 (無ければ NULL)。 */
static void *qi_row(void *obj, const char *name, const GUID *iid) {
    void **vt = *(void ***)obj;
    void *outp = NULL;
    HRESULT hr = ((QIFN)vt[0])(obj, iid, &outp);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(",out");
    put_hex((DWORD)(outp != NULL));
    put("\r\n");
    return outp;
}

/* PCM 16 ビットステレオ 44100 の形式を書く。 */
static void waveformat(BYTE *wfx) {
    DWORD i;
    for (i = 0; i < 18; i++) {
        wfx[i] = 0;
    }
    poke16(wfx, 0, 1);       /* WAVE_FORMAT_PCM */
    poke16(wfx, 2, 2);       /* channels */
    poke32(wfx, 4, 44100);
    poke32(wfx, 8, 176400);
    poke16(wfx, 12, 4);      /* block align */
    poke16(wfx, 14, 16);     /* bits */
}

/* 通知を使える二次バッファを作る。失敗なら NULL。 */
static void *make_notify_buffer(void *ds, DWORD bytes) {
    BYTE desc[0x18];
    BYTE wfx[18];
    void *buf = NULL;
    DWORD i;
    void **vt = *(void ***)ds;
    for (i = 0; i < sizeof desc; i++) { desc[i] = 0; }
    waveformat(wfx);
    poke32(desc, 0, 0x14);
    poke32(desc, 4, 0x1e0);
    poke32(desc, 8, bytes);
    poke32(desc, 0x10, (DWORD)wfx);
    if (((CSB)vt[3])(ds, desc, &buf, NULL) != 0) { return NULL; }
    return buf;
}

/* バッファの IDirectSoundNotify を引く。失敗なら NULL。 */
static void *notify_of(void *buf) {
    void **vt = *(void ***)buf;
    void *notify = NULL;
    if (((QIFN)vt[0])(buf, &IID_DSNOTIFY, &notify) != 0) { return NULL; }
    return notify;
}

/* バッファと通知を手放す。 */
static void release_notify_buffer(void *buf, void *notify) {
    if (notify != NULL) { ((RELF)(*(void ***)notify)[2])(notify); }
    if (buf != NULL) { ((RELF)(*(void ***)buf)[2])(buf); }
}

/* DSBUFFERDESC (0x14) を組み立てて CreateSoundBuffer の行を書く。 */
static void csb_row(void *ds, const char *name, DWORD flags, DWORD bytes, int with_wfx) {
    BYTE desc[0x18];
    BYTE wfx[18];
    void *buf;
    HRESULT hr;
    DWORD i;
    void **vt = *(void ***)ds;
    for (i = 0; i < sizeof desc; i++) {
        desc[i] = 0;
    }
    buf = NULL;
    waveformat(wfx);
    poke32(desc, 0, 0x14);
    poke32(desc, 4, flags);
    poke32(desc, 8, bytes);
    if (with_wfx) {
        poke32(desc, 0x10, (DWORD)wfx);
    }
    hr = ((CSB)vt[3])(ds, desc, &buf, NULL);
    put(name);
    put("=");
    put_hex((DWORD)hr);
    put(",out");
    put_hex((DWORD)(buf != NULL));
    put("\r\n");
    if (buf != NULL) {
        void **bvt = *(void ***)buf;
        ((RELF)bvt[2])(buf);
    }
}


/* 1 バイトを 2 桁の 16 進で書く。 */
static void put_hex8(unsigned char value) {
    char digits[3];
    digits[0] = (char)((value >> 4) < 10 ? '0' + (value >> 4) : 'a' + (value >> 4) - 10);
    digits[1] = (char)((value & 15) < 10 ? '0' + (value & 15) : 'a' + (value & 15) - 10);
    digits[2] = 0;
    put(digits);
}

/* 0 終端の文字列を 16 進で書く。文字そのものではなくバイトを確かめるため。 */
static void put_cstr_hex(const char *text) {
    if (text == NULL) {
        put("null");
        return;
    }
    while (*text != 0) {
        put_hex8((unsigned char)*text);
        text++;
    }
}

/* GUID の 16 バイトをそのまま 16 進で書く。 */
/* 列挙の呼び返し。文字列は実機の装置名なので、内容も確かめる。 */
static DWORD enum_seen;
static DWORD enum_cancel;

/* 装置の数・名前・GUID は機械と言語で変わる (808 は 5 個で日本語、CI のランナーは 2 個で英語) ので、
 * 必ずある最初の一次の装置 (GUID が NULL) の形だけを書く。 */
static BOOL WINAPI enum_callback(void *guid, const char *desc, const char *module, void *ctx) {
    if (enum_seen == 0) {
        put("enumcb=first,guidnull");
        put_hex((DWORD)(guid == NULL));
        put(",descnonempty");
        put_hex((DWORD)(desc != NULL && desc[0] != 0));
        put(",modulehex=");
        put_cstr_hex(module);
        put(",ctx");
        put_hex((DWORD)(ctx == (void *)0x12345678));
        put("\r\n");
    }
    enum_seen++;
    return enum_cancel ? FALSE : TRUE;
}

void entry(void) {
    HINSTANCE instance = GetModuleHandleA(NULL);
    HWND window;
    WNDCLASSA wc;
    void *ds = NULL;
    HRESULT hr;
    void **vt;
    BYTE caps[64];
    DWORD i;

    out = GetStdHandle(STD_OUTPUT_HANDLE);

    dsound = LoadLibraryA("dsound.dll");
    line("load", dsound != NULL);
    if (dsound == NULL) {
        ExitProcess(42);
    }
    create = (DSCREATE)GetProcAddress(dsound, "DirectSoundCreate");
    line("proc", create != NULL);
    {
        DSENUM enumerate = (DSENUM)GetProcAddress(dsound, "DirectSoundEnumerateA");
        line("enum-null", enumerate != NULL ? (DWORD)enumerate(NULL, NULL) : 0xffffffff);
        enum_seen = 0;
        enum_cancel = 0;
        line("enum-all-hr", enumerate != NULL ? (DWORD)enumerate(enum_callback, (void *)0x12345678) : 0xffffffff);
        line("enum-all-some", enum_seen >= 1);
        enum_seen = 0;
        enum_cancel = 1;
        line("enum-stop-hr", enumerate != NULL ? (DWORD)enumerate(enum_callback, (void *)0x12345678) : 0xffffffff);
        line("enum-stop-count", enum_seen);
    }

    /* 窓 — 協調レベルの測定に要る */
    wc.style = 0;
    wc.proc = DefWindowProcA;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = instance;
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeDsound";
    line("class", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeDsound", "dsound", WS_POPUP, 100, 100, 160, 120, NULL, NULL, instance, NULL);
    line("window", window != NULL);

    /* 作成の行列 */
    line("create-null-out", create(NULL, NULL, NULL) == 0 ? 1 : (DWORD)create(NULL, NULL, NULL));
    hr = create(NULL, &ds, NULL);
    put("create=");
    put_hex((DWORD)hr);
    put(",out");
    put_hex((DWORD)(ds != NULL));
    put("\r\n");
    {
        void *ds2 = NULL;
        HRESULT hr2 = create(NULL, &ds2, (void *)1);
        put("create-outer=");
        put_hex((DWORD)hr2);
        put(",out");
        put_hex((DWORD)(ds2 != NULL));
        put("\r\n");
        if (ds2 != NULL) {
            void **vt2 = *(void ***)ds2;
            ((RELF)vt2[2])(ds2);
        }
    }
    if (ds == NULL) {
        ExitProcess(42);
    }
    vt = *(void ***)ds;

    /* QI の行列 */
    {
        void *self = qi_row(ds, "qi-self", &IID_DS);
        void *unk = qi_row(ds, "qi-unknown", &IID_UNKNOWN);
        void *ds8 = qi_row(ds, "qi-ds8", &IID_DS8);
        void *notify = qi_row(ds, "qi-notify", &IID_DSNOTIFY);
        void *bogus = qi_row(ds, "qi-bogus", &IID_BOGUS);
        void *dsb = qi_row(ds, "qi-dsb", &IID_DSB);
        if (self) {
            void **v = *(void ***)self;
            line("qi-self-same", self == ds);
            ((RELF)v[2])(self);
        }
        if (unk) {
            void **v = *(void ***)unk;
            line("qi-unk-same", unk == ds);
            ((RELF)v[2])(unk);
        }
        if (ds8) {
            void **v = *(void ***)ds8;
            ((RELF)v[2])(ds8);
        }
        if (notify) {
            void **v = *(void ***)notify;
            ((RELF)v[2])(notify);
        }
        if (bogus) {
            void **v = *(void ***)bogus;
            ((RELF)v[2])(bogus);
        }
        if (dsb) {
            void **v = *(void ***)dsb;
            ((RELF)v[2])(dsb);
        }
    }

    /* 協調レベルの行列 — NULL 窓・正しい窓 × レベル 1..4・変な値 */
    {
        COOP coop = (COOP)vt[6];
        line("coop-null-1", (DWORD)coop(ds, NULL, 1));
        line("coop-win-1", (DWORD)coop(ds, window, 1));
        line("coop-win-2", (DWORD)coop(ds, window, 2));
        line("coop-win-3", (DWORD)coop(ds, window, 3));
        line("coop-win-4", (DWORD)coop(ds, window, 4));
        line("coop-win-0", (DWORD)coop(ds, window, 0));
        line("coop-win-5", (DWORD)coop(ds, window, 5));
        line("coop-win-ff", (DWORD)coop(ds, window, 0xff));
        line("coop-back-2", (DWORD)coop(ds, window, 2));
    }

    /* GetCaps — DSCAPS は 0x60 バイト。実行ごとに変わらないはずの構造的な値だけ */
    {
        GETCAPS getcaps = (GETCAPS)vt[4];
        for (i = 0; i < sizeof caps; i++) {
            caps[i] = 0;
        }
        poke32(caps, 0, 0x60);
        hr = getcaps(ds, caps);
        line("getcaps", (DWORD)hr);
        line("caps-size", *(DWORD *)(caps + 0));
        line("caps-flags", *(DWORD *)(caps + 4));
        line("caps-minrate", *(DWORD *)(caps + 8));
        line("caps-maxrate", *(DWORD *)(caps + 0xc));
    }

    /* 装置の小さいスロット — compact・speaker config・initialize */
    {
        DWORD spk = 0xdead;
        line("compact", (DWORD)((NOARG)vt[7])(ds));
        line("init-null", (DWORD)((ONEARG)vt[10])(ds, NULL));
        line("getspk-hr", (DWORD)((GETDWORD)vt[8])(ds, &spk));
        line("spk0", spk);
        line("setspk-0", (DWORD)((SETDWORD)vt[9])(ds, 0));
        spk = 0xdead;
        line("getspk2-hr", (DWORD)((GETDWORD)vt[8])(ds, &spk));
        line("spk-after0", spk);
        line("setspk-ff", (DWORD)((SETDWORD)vt[9])(ds, 0xffffffff));
        spk = 0xdead;
        line("getspk3-hr", (DWORD)((GETDWORD)vt[8])(ds, &spk));
        line("spk-afterff", spk);
    }

    /* バッファの作成の行列 — 協調レベル 2 (priority) の後 */
    csb_row(ds, "csb-primary", 1, 0, 0);
    csb_row(ds, "csb-sec", 0, 17640, 1);
    csb_row(ds, "csb-sec-nowfx", 0, 17640, 0);
    csb_row(ds, "csb-sec-zero", 0, 0, 1);
    csb_row(ds, "csb-sec-freq", 0x20, 17640, 1);
    csb_row(ds, "csb-sec-allctl", 0xe0, 17640, 1);
    csb_row(ds, "csb-primary-wfx", 1, 0, 1);
    csb_row(ds, "csb-primary-bytes", 1, 17640, 0);
    csb_row(ds, "csb-both", 1 | 0x20, 17640, 1);

    /* 協調レベルを据えない装置ではバッファを作れるか */
    {
        void *plain = NULL;
        if (create(NULL, &plain, NULL) == 0 && plain != NULL) {
            csb_row(plain, "csb-nocoop", 0, 17640, 1);
            ((RELF)(*(void ***)plain)[2])(plain);
        }
    }

    /* バッファの振る舞い — 二次・制御つき (周波数・パン・音量) の 17640 バイト */
    {
        BYTE desc[0x18];
        BYTE wfx[18];
        void *buf = NULL;
        void **bv;
        HRESULT bhr;
        DWORD st;
        DWORD i2;
        for (i2 = 0; i2 < sizeof desc; i2++) {
            desc[i2] = 0;
        }
        waveformat(wfx);
        poke32(desc, 0, 0x14);
        poke32(desc, 4, 0xe0); /* CTRLFREQUENCY|CTRLPAN|CTRLVOLUME */
        poke32(desc, 8, 17640);
        poke32(desc, 0x10, (DWORD)wfx);
        bhr = ((CSB)vt[3])(ds, desc, &buf, NULL);
        line("buf-make", (DWORD)bhr);
        if (buf != NULL) {
            bv = *(void ***)buf;
            {
                void *bself = qi_row(buf, "buf-qi-self", &IID_DSB);
                void *bunk = qi_row(buf, "buf-qi-unknown", &IID_UNKNOWN);
                void *bnotify = qi_row(buf, "buf-qi-notify", &IID_DSNOTIFY);
                void *bbogus = qi_row(buf, "buf-qi-bogus", &IID_BOGUS);
                if (bself) { line("buf-self-same", bself == buf); ((RELF)(*(void ***)bself)[2])(bself); }
                if (bunk) { line("buf-unk-same", bunk == buf); ((RELF)(*(void ***)bunk)[2])(bunk); }
                if (bnotify) { ((RELF)(*(void ***)bnotify)[2])(bnotify); }
                if (bbogus) { ((RELF)(*(void ***)bbogus)[2])(bbogus); }
            }
            {
                void *copy = (void *)0xdead;
                line("dup-sec", (DWORD)((DUPF)vt[5])(ds, buf, &copy));
                line("dup-sec-out", copy != NULL && copy != (void *)0xdead);
                if (copy != NULL && copy != (void *)0xdead) {
                    line("dup-sec-same", copy == buf);
                    ((RELF)(*(void ***)copy)[2])(copy);
                }
                copy = (void *)0xdead;
                line("dup-null", (DWORD)((DUPF)vt[5])(ds, NULL, &copy));
                line("dup-null-out", copy != NULL && copy != (void *)0xdead);
            }
            line("buf-init-null", (DWORD)((TWOARG)bv[10])(buf, NULL, NULL));
            line("buf-init-valid", (DWORD)((TWOARG)bv[10])(buf, ds, desc));
            line("buf-init-nods", (DWORD)((TWOARG)bv[10])(buf, NULL, desc));
            line("buf-init-nodesc", (DWORD)((TWOARG)bv[10])(buf, ds, NULL));
            line("buf-restore", (DWORD)((NOARG)bv[20])(buf));
            line("buf-setfmt-null", (DWORD)((ONEARG)bv[14])(buf, NULL));
            {
                void *fmtbuf = NULL;
                if (((DUPF)vt[5])(ds, buf, &fmtbuf) == 0 && fmtbuf != NULL) {
                    void **fv = *(void ***)fmtbuf;
                    BYTE wfx2[18];
                    DWORD written2 = 0;
                    waveformat(wfx2);
                    poke32(wfx2, 4, 22050);
                    poke32(wfx2, 8, 88200);
                    line("buf-setfmt-same", (DWORD)((ONEARG)fv[14])(fmtbuf, wfx));
                    line("buf-setfmt-diff", (DWORD)((ONEARG)fv[14])(fmtbuf, wfx2));
                    line("buf-getfmt2-hr", (DWORD)((GETFMT)fv[5])(fmtbuf, wfx2, 18, &written2));
                    line("buf-fmt2-rate", *(DWORD *)(wfx2 + 4));
                    ((RELF)fv[2])(fmtbuf);
                }
            }
            {
                BYTE pdesc[0x14];
                void *prim = NULL;
                HRESULT phr;
                for (i2 = 0; i2 < sizeof pdesc; i2++) { pdesc[i2] = 0; }
                poke32(pdesc, 0, 0x14);
                poke32(pdesc, 4, 1);
                phr = ((CSB)vt[3])(ds, pdesc, &prim, NULL);
                line("prim-make", (DWORD)phr);
                if (prim != NULL) {
                    void **pv = *(void ***)prim;
                    line("prim-setfmt", (DWORD)((ONEARG)pv[14])(prim, wfx));
                    line("prim-restore", (DWORD)((NOARG)pv[20])(prim));
                    ((RELF)pv[2])(prim);
                }
            }
            st = 0xdead;
            line("buf-status0-hr", (DWORD)((GETSTATUS)bv[9])(buf, &st));
            line("buf-status0", st);
            {
                BYTE out_wfx[18];
                DWORD written = 0;
                DWORD bcaps[5];
                for (i2 = 0; i2 < 18; i2++) { out_wfx[i2] = 0; }
                line("buf-getfmt-hr", (DWORD)((GETFMT)bv[5])(buf, out_wfx, 18, &written));
                line("buf-fmt-ch", *(unsigned short *)(out_wfx + 2));
                line("buf-fmt-rate", *(DWORD *)(out_wfx + 4));
                line("buf-fmt-bits", *(unsigned short *)(out_wfx + 14));
                for (i2 = 0; i2 < 20; i2++) { ((BYTE *)bcaps)[i2] = 0; }
                bcaps[0] = 20;
                line("buf-getcaps-hr", (DWORD)((GETBCAPS)bv[3])(buf, bcaps));
                line("buf-caps-flags", bcaps[1]);
                line("buf-caps-bytes", bcaps[2]);
            }
            {
                DWORD pp = 0xdead, wp = 0xdead;
                line("buf-pos0-hr", (DWORD)((GETPOS)bv[4])(buf, &pp, &wp));
                line("buf-pos0-play", pp);
                line("buf-pos0-write", wp);
            }
            {
                void *p1 = NULL, *p2 = NULL;
                DWORD b1 = 0, b2 = 0;
                line("lock-hr", (DWORD)((LOCKF)bv[11])(buf, 0, 880, &p1, &b1, &p2, &b2, 0));
                line("lock-b1", b1);
                line("lock-b2", b2);
                line("lock-p2null", p2 == NULL ? 1 : 0);
                line("unlock-hr", (DWORD)((UNLOCKF)bv[19])(buf, p1, b1, p2, b2));
                p1 = NULL; p2 = NULL; b1 = 0; b2 = 0;
                line("lockw-hr", (DWORD)((LOCKF)bv[11])(buf, 17000, 2000, &p1, &b1, &p2, &b2, 0));
                line("lockw-b1", b1);
                line("lockw-b2", b2);
                line("lockw-p2null", p2 == NULL ? 1 : 0);
                line("unlockw-hr", (DWORD)((UNLOCKF)bv[19])(buf, p1, b1, p2, b2));
                p1 = NULL; p2 = NULL; b1 = 0; b2 = 0;
                line("lock-outside", (DWORD)((LOCKF)bv[11])(buf, 20000, 100, &p1, &b1, &p2, &b2, 0));
                line("lock-overrun", (DWORD)((LOCKF)bv[11])(buf, 0, 99999, &p1, &b1, &p2, &b2, 0));
                line("lock-zero", (DWORD)((LOCKF)bv[11])(buf, 0, 0, &p1, &b1, &p2, &b2, 0));
                if (b1 != 0 || b2 != 0) { ((UNLOCKF)bv[19])(buf, p1, b1, p2, b2); }
            }
            {
                LONG v = 0x7fff;
                DWORD f = 0;
                line("getvol-hr", (DWORD)((GETVOL)bv[6])(buf, &v));
                line("vol0", (DWORD)v);
                line("setvol-0", (DWORD)((SETVOL)bv[15])(buf, 0));
                line("setvol-neg", (DWORD)((SETVOL)bv[15])(buf, -10000));
                line("setvol-pos", (DWORD)((SETVOL)bv[15])(buf, 100));
                line("setvol-min", (DWORD)((SETVOL)bv[15])(buf, -20000));
                line("getpan0-hr", (DWORD)((GETPAN)bv[7])(buf, &v));
                line("pan0", (DWORD)v);
                line("setpan-0", (DWORD)((SETPAN)bv[16])(buf, 0));
                line("setpan-neg", (DWORD)((SETPAN)bv[16])(buf, -10000));
                line("setpan-pos", (DWORD)((SETPAN)bv[16])(buf, 10000));
                line("setpan-over", (DWORD)((SETPAN)bv[16])(buf, 20000));
                line("getfreq-hr", (DWORD)((GETFREQ)bv[8])(buf, &f));
                line("freq0", f);
                line("setfreq-22050", (DWORD)((SETFREQ)bv[17])(buf, 22050));
                line("setfreq-low", (DWORD)((SETFREQ)bv[17])(buf, 50));
                line("setfreq-high", (DWORD)((SETFREQ)bv[17])(buf, 200000));
                line("setfreq-zero", (DWORD)((SETFREQ)bv[17])(buf, 0));
                ((GETFREQ)bv[8])(buf, &f);
                line("freq-after", f);
                ((SETFREQ)bv[17])(buf, 44100);
            }
            {
                HANDLE idle = CreateEventA(NULL, 1, 0, NULL);
                DWORD pp = 0, wp = 0;
                DWORD waits;
                line("play-hr", (DWORD)((PLAY)bv[12])(buf, 0, 0, 0));
                st = 0;
                ((GETSTATUS)bv[9])(buf, &st);
                line("status-playing", st);
                /* 装置が鳴らし始めるまでの時間は機械による (CI の仮想の装置は 60 ms で動かないことがある)。
                   位置が動くまで 20 ms ずつ、2 秒まで待つ。一度だけの再生は 100 ms で終わり、その後の位置は
                   0 のまま動かないので、待つ前に繰り返しへ替える (遅い機械は一回の待ちで 100 ms を超える)。 */
                ((PLAY)bv[12])(buf, 0, 0, 1);
                for (waits = 0; waits < 100; waits++) {
                    WaitForSingleObject(idle, 20);
                    ((GETPOS)bv[4])(buf, &pp, &wp);
                    if (pp != 0) {
                        break;
                    }
                }
                line("pos-advanced", pp != 0 ? 1 : 0);
                line("pos-write-nonzero", wp != 0 ? 1 : 0);
                line("stop-hr", (DWORD)((STOPF)bv[18])(buf));
                st = 0;
                ((GETSTATUS)bv[9])(buf, &st);
                line("status-stopped", st);
                pp = 0; wp = 0;
                ((GETPOS)bv[4])(buf, &pp, &wp);
                line("pos-after-stop-zero", pp == 0 ? 1 : 0);
                line("setpos0-hr", (DWORD)((SETPOS)bv[13])(buf, 0));
                line("setpos-outside", (DWORD)((SETPOS)bv[13])(buf, 99999));
                line("play-loop", (DWORD)((PLAY)bv[12])(buf, 0, 0, 1));
                st = 0;
                ((GETSTATUS)bv[9])(buf, &st);
                line("status-looping", st);
                line("stop2-hr", (DWORD)((STOPF)bv[18])(buf));
                line("stop-stopped", (DWORD)((STOPF)bv[18])(buf));
            }
            {
                BYTE ndesc[0x14];
                BYTE nwfx[18];
                void *nbuf = NULL;
                HRESULT nhr;
                for (i2 = 0; i2 < sizeof ndesc; i2++) { ndesc[i2] = 0; }
                waveformat(nwfx);
                poke32(ndesc, 0, 0x14);
                poke32(ndesc, 4, 0x1e0); /* CTRLFREQUENCY|CTRLPAN|CTRLVOLUME|CTRLPOSITIONNOTIFY */
                poke32(ndesc, 8, 17640);
                poke32(ndesc, 0x10, (DWORD)nwfx);
                nhr = ((CSB)vt[3])(ds, ndesc, &nbuf, NULL);
                line("ntfy-make", (DWORD)nhr);
                if (nbuf != NULL) {
                    void **nbv = *(void ***)nbuf;
                    void *notify = NULL;
                    HRESULT qhr = ((QIFN)nbv[0])(nbuf, &IID_DSNOTIFY, &notify);
                    line("ntfy-qi", (DWORD)qhr);
                    line("ntfy-qi-out", notify != NULL);
                    if (notify != NULL) {
                        void **nv = *(void ***)notify;
                        HANDLE ev1 = CreateEventA(NULL, 1, 0, NULL);
                        HANDLE ev2 = CreateEventA(NULL, 1, 0, NULL);
                        BYTE posn[16];
                        void *nself = qi_row(notify, "ntfy-qi-self", &IID_DSNOTIFY);
                        void *nunk = qi_row(notify, "ntfy-qi-unknown", &IID_UNKNOWN);
                        if (nself) { line("ntfy-self-same", nself == notify); ((RELF)(*(void ***)nself)[2])(nself); }
                        if (nunk) { line("ntfy-unk-same", nunk == notify); ((RELF)(*(void ***)nunk)[2])(nunk); }
                        line("snp-null0", (DWORD)((SNP)nv[3])(notify, 0, NULL));
                        line("snp-null1", (DWORD)((SNP)nv[3])(notify, 1, NULL));
                        for (i2 = 0; i2 < sizeof posn; i2++) { posn[i2] = 0; }
                        poke32(posn, 0, 100);
                        poke32(posn, 4, (DWORD)ev1);
                        line("snp-valid1", (DWORD)((SNP)nv[3])(notify, 1, posn));
                        poke32(posn, 0, 17640);
                        line("snp-end", (DWORD)((SNP)nv[3])(notify, 1, posn));
                        poke32(posn, 0, 17641);
                        line("snp-outside", (DWORD)((SNP)nv[3])(notify, 1, posn));
                        poke32(posn, 0, 0xffffffff);
                        line("snp-stoppos", (DWORD)((SNP)nv[3])(notify, 1, posn));
                        poke32(posn, 0, 100);
                        poke32(posn, 4, 0);
                        line("snp-nullevent", (DWORD)((SNP)nv[3])(notify, 1, posn));
                        poke32(posn, 4, (DWORD)ev1);
                        poke32(posn, 8, 100);
                        poke32(posn, 12, (DWORD)ev2);
                        line("snp-dup", (DWORD)((SNP)nv[3])(notify, 2, posn));
                        poke32(posn, 0, 882);
                        poke32(posn, 4, (DWORD)ev1);
                        poke32(posn, 8, 0xffffffff);
                        poke32(posn, 12, (DWORD)ev2);
                        line("snp-signal-setup", (DWORD)((SNP)nv[3])(notify, 2, posn));
                        line("ntfy-play", (DWORD)((PLAY)nbv[12])(nbuf, 0, 0, 0));
                        line("ntfy-wait-pos", WaitForSingleObject(ev1, 500) == 0 ? 1 : 0);
                        line("ntfy-stop", (DWORD)((STOPF)nbv[18])(nbuf));
                        line("ntfy-wait-stop", WaitForSingleObject(ev2, 500) == 0 ? 1 : 0);
                        CloseHandle(ev1);
                        CloseHandle(ev2);
                        line("ntfy-rel", ((RELF)nv[2])(notify));
                    }
                    line("ntfy-buf-rel", ((RELF)nbv[2])(nbuf));
                }
            }
            /* Notify の境界 — 重複イベント・二度目の QI・再生中の張り替え */
            {
                void *qb = make_notify_buffer(ds, 17640);
                if (qb != NULL) {
                    void *q1 = notify_of(qb);
                    void *q2 = notify_of(qb);
                    line("ntfy-again-same", q1 != NULL && q1 == q2 ? 1 : 0);
                    if (q1 != NULL) { ((RELF)(*(void ***)q1)[2])(q1); }
                    if (q2 != NULL) { line("ntfy-rel2", ((RELF)(*(void ***)q2)[2])(q2)); }
                    {
                        void *q3 = notify_of(qb);
                        line("ntfy-requery", q3 != NULL ? 1 : 0);
                        line("ntfy-requery-same", q3 != NULL && q3 == q1 ? 1 : 0);
                        if (q3 != NULL) { ((RELF)(*(void ***)q3)[2])(q3); }
                    }
                    ((RELF)(*(void ***)qb)[2])(qb);
                }
            }
            {
                void *dbuf = make_notify_buffer(ds, 17640);
                void *dn = dbuf != NULL ? notify_of(dbuf) : NULL;
                if (dn != NULL) {
                    HANDLE dev = CreateEventA(NULL, 1, 0, NULL);
                    BYTE dp[16];
                    for (i2 = 0; i2 < sizeof dp; i2++) { dp[i2] = 0; }
                    poke32(dp, 0, 100);
                    poke32(dp, 4, (DWORD)dev);
                    poke32(dp, 8, 200);
                    poke32(dp, 12, (DWORD)dev);
                    line("snp-dupevent", (DWORD)((SNP)(*(void ***)dn)[3])(dn, 2, dp));
                    line("snp-playing", (DWORD)((PLAY)(*(void ***)dbuf)[12])(dbuf, 0, 0, 0));
                    line("snp-playing-set", (DWORD)((SNP)(*(void ***)dn)[3])(dn, 2, dp));
                    line("snp-playing-clear", (DWORD)((SNP)(*(void ***)dn)[3])(dn, 0, NULL));
                    line("snp-playing-stop", (DWORD)((STOPF)(*(void ***)dbuf)[18])(dbuf));
                    CloseHandle(dev);
                }
                release_notify_buffer(dbuf, dn);
            }
            /* 自然な終わりの STOP 通知 */
            {
                void *ebuf = make_notify_buffer(ds, 1764);
                void *en = ebuf != NULL ? notify_of(ebuf) : NULL;
                if (en != NULL) {
                    HANDLE eev = CreateEventA(NULL, 1, 0, NULL);
                    BYTE ep[8];
                    for (i2 = 0; i2 < sizeof ep; i2++) { ep[i2] = 0; }
                    poke32(ep, 0, 0xffffffff);
                    poke32(ep, 4, (DWORD)eev);
                    line("nat-setup", (DWORD)((SNP)(*(void ***)en)[3])(en, 1, ep));
                    line("nat-play", (DWORD)((PLAY)(*(void ***)ebuf)[12])(ebuf, 0, 0, 0));
                    line("nat-wait-stop", WaitForSingleObject(eev, 500) == 0 ? 1 : 0);
                    {
                        DWORD nst = 0;
                        line("nat-status-hr", (DWORD)((GETSTATUS)(*(void ***)ebuf)[9])(ebuf, &nst));
                        line("nat-status", nst);
                    }
                    line("nat-stop-after", (DWORD)((STOPF)(*(void ***)ebuf)[18])(ebuf));
                    line("nat-wait-after", WaitForSingleObject(eev, 100) == 0 ? 1 : 0);
                    CloseHandle(eev);
                }
                release_notify_buffer(ebuf, en);
            }
            /* 位置 0 とループの通知 */
            {
                void *zbuf = make_notify_buffer(ds, 17640);
                void *zn = zbuf != NULL ? notify_of(zbuf) : NULL;
                if (zn != NULL) {
                    HANDLE zev = CreateEventA(NULL, 1, 0, NULL);
                    BYTE zp[8];
                    for (i2 = 0; i2 < sizeof zp; i2++) { zp[i2] = 0; }
                    poke32(zp, 0, 0);
                    poke32(zp, 4, (DWORD)zev);
                    line("pos0-setup", (DWORD)((SNP)(*(void ***)zn)[3])(zn, 1, zp));
                    line("pos0-play", (DWORD)((PLAY)(*(void ***)zbuf)[12])(zbuf, 0, 0, 0));
                    line("pos0-wait", WaitForSingleObject(zev, 150) == 0 ? 1 : 0);
                    line("pos0-stop", (DWORD)((STOPF)(*(void ***)zbuf)[18])(zbuf));
                    CloseHandle(zev);
                }
                release_notify_buffer(zbuf, zn);
            }
            {
                void *xbuf = make_notify_buffer(ds, 17640);
                void *xn = xbuf != NULL ? notify_of(xbuf) : NULL;
                if (xn != NULL) {
                    HANDLE xev = CreateEventA(NULL, 1, 0, NULL);
                    BYTE xp[8];
                    for (i2 = 0; i2 < sizeof xp; i2++) { xp[i2] = 0; }
                    poke32(xp, 0, 1000);
                    poke32(xp, 4, (DWORD)xev);
                    line("startpos-setpos", (DWORD)((SETPOS)(*(void ***)xbuf)[13])(xbuf, 1000));
                    line("startpos-setup", (DWORD)((SNP)(*(void ***)xn)[3])(xn, 1, xp));
                    line("startpos-play", (DWORD)((PLAY)(*(void ***)xbuf)[12])(xbuf, 0, 0, 0));
                    line("startpos-wait", WaitForSingleObject(xev, 150) == 0 ? 1 : 0);
                    line("startpos-stop", (DWORD)((STOPF)(*(void ***)xbuf)[18])(xbuf));
                    CloseHandle(xev);
                }
                release_notify_buffer(xbuf, xn);
            }
            {
                void *lbuf = make_notify_buffer(ds, 17640);
                void *ln = lbuf != NULL ? notify_of(lbuf) : NULL;
                if (ln != NULL) {
                    HANDLE lev = CreateEventA(NULL, 0, 0, NULL);
                    BYTE lp[8];
                    for (i2 = 0; i2 < sizeof lp; i2++) { lp[i2] = 0; }
                    poke32(lp, 0, 882);
                    poke32(lp, 4, (DWORD)lev);
                    line("loop-setup", (DWORD)((SNP)(*(void ***)ln)[3])(ln, 1, lp));
                    line("loop-play", (DWORD)((PLAY)(*(void ***)lbuf)[12])(lbuf, 0, 0, 1));
                    line("loop-wait1", WaitForSingleObject(lev, 500) == 0 ? 1 : 0);
                    line("loop-wait2", WaitForSingleObject(lev, 500) == 0 ? 1 : 0);
                    line("loop-stop", (DWORD)((STOPF)(*(void ***)lbuf)[18])(lbuf));
                    CloseHandle(lev);
                }
                release_notify_buffer(lbuf, ln);
            }
            /* 再生中に位置を越えて飛ばしたとき */
            {
                void *jbuf = make_notify_buffer(ds, 17640);
                void *jn = jbuf != NULL ? notify_of(jbuf) : NULL;
                if (jn != NULL) {
                    HANDLE jev = CreateEventA(NULL, 1, 0, NULL);
                    BYTE jp[8];
                    for (i2 = 0; i2 < sizeof jp; i2++) { jp[i2] = 0; }
                    poke32(jp, 0, 5000);
                    poke32(jp, 4, (DWORD)jev);
                    line("jump-setup", (DWORD)((SNP)(*(void ***)jn)[3])(jn, 1, jp));
                    line("jump-play", (DWORD)((PLAY)(*(void ***)jbuf)[12])(jbuf, 0, 0, 0));
                    line("jump-setpos", (DWORD)((SETPOS)(*(void ***)jbuf)[13])(jbuf, 6000));
                    line("jump-wait", WaitForSingleObject(jev, 150) == 0 ? 1 : 0);
                    line("jump-stop", (DWORD)((STOPF)(*(void ***)jbuf)[18])(jbuf));
                    CloseHandle(jev);
                }
                release_notify_buffer(jbuf, jn);
            }
            /* 一度鳴らしてから後ろへ位置を戻したとき */
            {
                void *bbuf = make_notify_buffer(ds, 17640);
                void *bn = bbuf != NULL ? notify_of(bbuf) : NULL;
                if (bn != NULL) {
                    HANDLE bev = CreateEventA(NULL, 0, 0, NULL);
                    BYTE bp[8];
                    for (i2 = 0; i2 < sizeof bp; i2++) { bp[i2] = 0; }
                    poke32(bp, 0, 4410);
                    poke32(bp, 4, (DWORD)bev);
                    line("back-setup", (DWORD)((SNP)(*(void ***)bn)[3])(bn, 1, bp));
                    line("back-play", (DWORD)((PLAY)(*(void ***)bbuf)[12])(bbuf, 0, 0, 0));
                    line("back-wait1", WaitForSingleObject(bev, 100) == 0 ? 1 : 0);
                    line("back-setpos", (DWORD)((SETPOS)(*(void ***)bbuf)[13])(bbuf, 0));
                    line("back-wait2", WaitForSingleObject(bev, 100) == 0 ? 1 : 0);
                    line("back-stop", (DWORD)((STOPF)(*(void ***)bbuf)[18])(bbuf));
                    CloseHandle(bev);
                }
                release_notify_buffer(bbuf, bn);
            }
            /* 通知の interface を手放しても登録が残るか */
            {
                void *rbuf = make_notify_buffer(ds, 17640);
                void *rn = rbuf != NULL ? notify_of(rbuf) : NULL;
                if (rn != NULL) {
                    HANDLE rev = CreateEventA(NULL, 0, 0, NULL);
                    BYTE rp[8];
                    for (i2 = 0; i2 < sizeof rp; i2++) { rp[i2] = 0; }
                    poke32(rp, 0, 4410);
                    poke32(rp, 4, (DWORD)rev);
                    line("norel-setup", (DWORD)((SNP)(*(void ***)rn)[3])(rn, 1, rp));
                    line("norel-play", (DWORD)((PLAY)(*(void ***)rbuf)[12])(rbuf, 0, 0, 0));
                    line("norel-release", ((RELF)(*(void ***)rn)[2])(rn));
                    line("norel-wait", WaitForSingleObject(rev, 100) == 0 ? 1 : 0);
                    line("norel-stop", (DWORD)((STOPF)(*(void ***)rbuf)[18])(rbuf));
                    CloseHandle(rev);
                    rn = NULL;
                }
                release_notify_buffer(rbuf, rn);
            }
            line("buf-rel", ((RELF)bv[2])(buf));
        }
    }

    /* 通知イベントを閉じた後の所有権: 名前つきイベントで、DirectSound が対象を保持するか確かめる。 */
    {
        void *cbuf = make_notify_buffer(ds, 17640);
        if (cbuf != NULL) {
            void *cn = notify_of(cbuf);
            if (cn != NULL) {
                BYTE positions[8];
                HANDLE cev = CreateEventA(NULL, FALSE, FALSE, "sake-dsound-close-event");
                HANDLE reopened;
                line("clv-create", (DWORD)(cev != NULL));
                poke32(positions, 0, 882);
                poke32(positions, 4, (DWORD)cev);
                line("clv-setup", (DWORD)((SNP)(*(void ***)cn)[3])(cn, 1, positions));
                {
                    HANDLE again = CreateEventA(NULL, FALSE, FALSE, "sake-dsound-close-event");
                    line("clv-again", (DWORD)(again != NULL));
                    line("clv-againerr", GetLastError());
                    line("clv-againset", (DWORD)SetEvent(cev));
                    if (again != NULL) {
                        line("clv-againwait", WaitForSingleObject(again, 0));
                        CloseHandle(again);
                    }
                }
                line("clv-close", (DWORD)CloseHandle(cev));
                line("clv-play", (DWORD)((PLAY)(*(void ***)cbuf)[12])(cbuf, 0, 0, 0));
                Sleep(30);
                SetLastError(0);
                reopened = CreateEventA(NULL, FALSE, FALSE, "sake-dsound-close-event");
                line("clv-reopen", (DWORD)(reopened != NULL));
                line("clv-reopenerr", GetLastError());
                if (reopened != NULL) {
                    line("clv-wait", WaitForSingleObject(reopened, 0));
                    CloseHandle(reopened);
                }
                line("clv-stop", (DWORD)((STOPF)(*(void ***)cbuf)[18])(cbuf));
                release_notify_buffer(cbuf, cn);
            } else if (cbuf != NULL) {
                ((RELF)(*(void ***)cbuf)[2])(cbuf);
            }
        }
    }

    /* バッファと通知の参照の数え方 */
    {
        void *lbuf = make_notify_buffer(ds, 17640);
        if (lbuf != NULL) {
            void *ln = notify_of(lbuf);
            line("life-qi", ln != NULL ? 1 : 0);
            line("life-bufrel", ((RELF)(*(void ***)lbuf)[2])(lbuf));
            if (ln != NULL) {
                line("life-nrel", ((RELF)(*(void ***)ln)[2])(ln));
            }
        }
    }

    /* バッファを先に手放した後の通知の interface */
    {
        void *ubuf = make_notify_buffer(ds, 17640);
        if (ubuf != NULL) {
            void *un = notify_of(ubuf);
            line("use-qi", un != NULL ? 1 : 0);
            line("use-bufrel", ((RELF)(*(void ***)ubuf)[2])(ubuf));
            if (un != NULL) {
                HANDLE uev = CreateEventA(NULL, 0, 0, NULL);
                BYTE up[8];
                DWORD iz;
                for (iz = 0; iz < sizeof up; iz++) { up[iz] = 0; }
                line("use-clear", (DWORD)((SNP)(*(void ***)un)[3])(un, 0, NULL));
                poke32(up, 0, 4410);
                poke32(up, 4, (DWORD)uev);
                line("use-set", (DWORD)((SNP)(*(void ***)un)[3])(un, 1, up));
                line("use-nrel", ((RELF)(*(void ***)un)[2])(un));
                CloseHandle(uev);
            }
        }
    }

    line("rel-main", ((RELF)vt[2])(ds));

    /* 参照の規則: 新しく作ってすぐ手放すと何が返るか。二つ作ると同じか。 */
    {
        void *fresh = NULL;
        void *second = NULL;
        HRESULT hr1 = create(NULL, &fresh, NULL);
        HRESULT hr2 = create(NULL, &second, NULL);
        line("create2", (DWORD)hr1 == 0 && (DWORD)hr2 == 0 ? 1 : 0);
        line("same-object", fresh == second ? 1 : 0);
        if (fresh != NULL) {
            void **fv = *(void ***)fresh;
            line("rel-fresh-1", ((RELF)fv[2])(fresh));
        }
        if (second != NULL && second != fresh) {
            void **sv = *(void ***)second;
            line("rel-second", ((RELF)sv[2])(second));
        }
        /* 作ってすぐの一度目の解放 — 内部参照が無ければ 0 */
        {
            void *third = NULL;
            if (create(NULL, &third, NULL) == 0 && third != NULL) {
                void **tv = *(void ***)third;
                line("rel-third-only", ((RELF)tv[2])(third));
            }
        }
    }
    ExitProcess(42);
}
