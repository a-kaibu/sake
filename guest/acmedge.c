/*
 * 音の圧縮の管理 (msacm32) の、引数の端の縦断シナリオ: 閉じた流れと知らないハンドル、知らない旗、足りない構造、知らせの受け手、
 * フィルター、欄を決めた ADPCM の勧め。
 *
 * 書くもの: 引数ごとの答えと最後のエラー、知らせの受け手に届いた知らせ。ハンドルと番地の数値は書かず、同じかどうかだけを書く。
 */
#include "acm.h"

typedef HANDLE HACMDRIVERID;
typedef BOOL(CALLBACK *DRIVERENUM)(HACMDRIVERID id, UPTR instance, DWORD support);

IMPORT UINT WINAPI acmDriverEnum(DRIVERENUM callback, UPTR instance, DWORD flags);
IMPORT UINT WINAPI acmDriverOpen(HACMDRIVER *driver, HACMDRIVERID id, DWORD flags);
IMPORT UINT WINAPI acmDriverClose(HACMDRIVER driver, DWORD flags);
IMPORT UINT WINAPI acmDriverID(HANDLE object, HACMDRIVERID *id, DWORD flags);
IMPORT UINT WINAPI acmDriverDetailsA(HACMDRIVERID id, void *details, DWORD flags);
IMPORT UINT WINAPI acmDriverDetailsW(HACMDRIVERID id, void *details, DWORD flags);
IMPORT UINT WINAPI acmFormatTagDetailsA(HACMDRIVER driver, void *details, DWORD flags);
IMPORT HANDLE WINAPI CreateEventA(void *security, BOOL manual, BOOL initial, const char *name);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE object, DWORD milliseconds);

#define FUNCTION 0x30000u
#define EVENT 0x50000u

static HACMDRIVERID ids[16];
static DWORD count;
static BYTE from_bytes[4096];
static BYTE to_bytes[8192];
static ACMSTREAMHEADER head;
static HACMSTREAM made;

static void end(void) {
    put("\r\n");
}

static void say(const char *name, UINT got) {
    answer(name, got);
    end();
}

static BOOL CALLBACK collect(HACMDRIVERID id, UPTR instance, DWORD support) {
    (void)instance;
    (void)support;
    if (count < 16) {
        ids[count] = id;
    }
    count++;
    return TRUE;
}

static void CALLBACK heard(HACMSTREAM stream, UINT message, UPTR instance, UPTR first, UPTR second) {
    DWORD error = GetLastError();
    put_value("  heard", message);
    put(stream == made ? " same" : " other");
    put_value(" instance", (DWORD)instance);
    put(first == (UPTR)&head ? " head" : first == 0 ? " zero" : " value");
    put_value(" second", (DWORD)second);
    put_value(" error", error);
    put_value(" status", head.status);
    end();
    SetLastError(error);
}

static void fill(DWORD size) {
    zero(&head, sizeof head);
    head.size = sizeof head;
    head.source = from_bytes;
    head.source_length = 512;
    head.target = to_bytes;
    head.target_length = size;
}

/* 一つの流れを、知らせの受け手を決めて通す。 */
static void flow(const char *name, const FORMAT *from, const FORMAT *to, UPTR callback, UPTR instance, DWORD flags) {
    HANDLE event = (flags & 0x70000) == EVENT ? (HANDLE)callback : NULL;
    put(name);
    put_value(" flags", flags);
    end();
    fill(sizeof to_bytes);
    made = NULL;
    SetLastError(MARK);
    say(" open", acmStreamOpen(&made, NULL, from, to, NULL, callback, instance, flags));
    if (event != NULL) {
        put_value(" event", WaitForSingleObject(event, 0));
        end();
    }
    if (made == NULL) {
        return;
    }
    SetLastError(MARK);
    say(" prepare", acmStreamPrepareHeader(made, &head, 0));
    SetLastError(MARK);
    say(" convert", acmStreamConvert(made, &head, 0));
    if (event != NULL) {
        put_value(" event", WaitForSingleObject(event, 100));
        end();
    }
    put_value(" status", head.status);
    put_value(" used", head.source_used);
    put_value(" wrote", head.target_used);
    end();
    SetLastError(MARK);
    say(" reset", acmStreamReset(made, 0));
    SetLastError(MARK);
    say(" unprepare", acmStreamUnprepareHeader(made, &head, 0));
    SetLastError(MARK);
    say(" close", acmStreamClose(made, 0));
    if (event != NULL) {
        put_value(" event", WaitForSingleObject(event, 0));
        end();
    }
}

/* 流れでないハンドルに、流れの関数の全てを呼ぶ。 */
static void strangers(const char *name, HANDLE handle) {
    DWORD size = 0x55555555;
    put(name);
    end();
    fill(sizeof to_bytes);
    SetLastError(MARK);
    answer(" size", acmStreamSize(handle, 512, &size, 0));
    put_value(" size", size);
    end();
    SetLastError(MARK);
    say(" size.flag", acmStreamSize(handle, 512, &size, 7));
    SetLastError(MARK);
    answer(" prepare", acmStreamPrepareHeader(handle, &head, 0));
    put_value(" status", head.status);
    end();
    SetLastError(MARK);
    say(" prepare.flag", acmStreamPrepareHeader(handle, &head, 1));
    head.source_used = 7;
    head.target_used = 7;
    SetLastError(MARK);
    answer(" convert", acmStreamConvert(handle, &head, 0));
    put_value(" used", head.source_used);
    put_value(" wrote", head.target_used);
    end();
    head.status = 0x20000;
    SetLastError(MARK);
    answer(" convert.prepared", acmStreamConvert(handle, &head, 0));
    put_value(" used", head.source_used);
    put_value(" wrote", head.target_used);
    end();
    SetLastError(MARK);
    answer(" unprepare", acmStreamUnprepareHeader(handle, &head, 0));
    put_value(" status", head.status);
    end();
    SetLastError(MARK);
    say(" reset", acmStreamReset(handle, 0));
    SetLastError(MARK);
    say(" reset.flag", acmStreamReset(handle, 1));
    SetLastError(MARK);
    say(" close", acmStreamClose(handle, 0));
    SetLastError(MARK);
    say(" close.flag", acmStreamClose(handle, 1));
}

static void metrics(const char *name, HANDLE object) {
    static const WORD asked[] = {0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 30, 31, 32, 49, 50, 51, 52, 99, 100, 101, 102, 999};
    DWORD i;
    put(name);
    end();
    for (i = 0; i < sizeof asked / sizeof asked[0]; i++) {
        DWORD value = 0x55555555;
        SetLastError(MARK);
        answer(" metric", acmMetrics(object, asked[i], &value));
        put_value(" which", asked[i]);
        put_value(" value", value);
        end();
    }
}

static void drivers(void) {
    static DWORD words[452];
    static const DWORD sizes[] = {0, 3, 4, 8, 40, 100, 900, 919, 920, 921, 1799, 1800, 1801};
    static const DWORD enumerated[] = {1, 0x40000000, 0x80000000u, 0xC0000000u};
    HACMDRIVER driver = NULL;
    HACMDRIVER again = NULL;
    FORMAT plain;
    DWORD i;
    int wide;
    pcm_format(&plain, 1, 22050, 16);
    for (i = 0; i < 4; i++) {
        count = 0;
        SetLastError(MARK);
        answer("enum", acmDriverEnum(collect, 0, enumerated[i]));
        put_value(" flags", enumerated[i]);
        put_value(" count", count);
        end();
    }
    count = 0;
    acmDriverEnum(collect, 0, 0);
    for (wide = 0; wide < 2; wide++) {
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
            DWORD last = 0;
            DWORD at;
            for (at = 0; at < sizeof words; at++) {
                ((BYTE *)words)[at] = 0xEE;
            }
            words[0] = sizes[i];
            SetLastError(MARK);
            answer(wide ? "details.wide" : "details", wide ? acmDriverDetailsW(ids[1], words, 0) : acmDriverDetailsA(ids[1], words, 0));
            for (at = 0; at < sizeof words; at++) {
                if (((BYTE *)words)[at] != 0xEE) {
                    last = at;
                }
            }
            put_value(" given", sizes[i]);
            put_value(" size", words[0]);
            put_value(" last", last);
            end();
        }
        words[0] = wide ? 1800 : 920;
        SetLastError(MARK);
        say(" flag", wide ? acmDriverDetailsW(ids[0], words, 1) : acmDriverDetailsA(ids[0], words, 1));
        SetLastError(MARK);
        say(" null", wide ? acmDriverDetailsW(ids[0], NULL, 0) : acmDriverDetailsA(ids[0], NULL, 0));
        SetLastError(MARK);
        say(" bad", wide ? acmDriverDetailsW((HANDLE)0x1234, words, 0) : acmDriverDetailsA((HANDLE)0x1234, words, 0));
        SetLastError(MARK);
        say(" null.flag", wide ? acmDriverDetailsW(NULL, words, 1) : acmDriverDetailsA(NULL, words, 1));
        SetLastError(MARK);
        say(" null.null", wide ? acmDriverDetailsW(NULL, NULL, 1) : acmDriverDetailsA(NULL, NULL, 1));
    }
    for (i = 0; i < 6; i++) {
        static const DWORD small[] = {4, 8, 20, 32, 36, 39, 40, 41, 1801};
        DWORD j;
        for (j = 0; j < sizeof small / sizeof small[0]; j++) {
            DWORD last = 0;
            DWORD at;
            for (at = 0; at < sizeof words; at++) {
                ((BYTE *)words)[at] = 0xEE;
            }
            words[0] = small[j];
            SetLastError(MARK);
            answer("details.small", acmDriverDetailsW(ids[i], words, 0));
            for (at = 0; at < sizeof words; at++) {
                if (((BYTE *)words)[at] != 0xEE) {
                    last = at;
                }
            }
            put_value(" driver", i);
            put_value(" given", small[j]);
            put_value(" size", words[0]);
            put_value(" last", last);
            end();
        }
    }
    /* 名前の欄の場所は hicon の幅で決まる。 */
    for (i = 0; i < 6; i++) {
        DWORD head = sizeof(void *) == 8 ? 48 : 40;
        zero(words, sizeof words);
        words[0] = head + 880;
        SetLastError(MARK);
        answer("names", acmDriverDetailsA(ids[i], words, 0));
        put_value(" short", words[head / 4]);
        put_value(" long", words[(head + 32) / 4]);
        put_value(" copyright", words[(head + 160) / 4]);
        end();
    }
    driver = (HACMDRIVER)0x55555555;
    SetLastError(MARK);
    answer("open.flag", acmDriverOpen(&driver, ids[0], 1));
    put(driver == NULL ? " null" : driver == (HACMDRIVER)0x55555555 ? " kept" : " made");
    end();
    SetLastError(MARK);
    answer("open.bad", acmDriverOpen(&driver, (HANDLE)0x1234, 0));
    put(driver == NULL ? " null" : driver == (HACMDRIVER)0x55555555 ? " kept" : " made");
    end();
    acmDriverOpen(&driver, ids[0], 0);
    SetLastError(MARK);
    answer("open.driver", acmDriverOpen(&again, (HACMDRIVERID)driver, 0));
    put(again == NULL ? " null" : " made");
    end();
    words[0] = 920;
    SetLastError(MARK);
    say("details.driver", acmDriverDetailsA((HACMDRIVERID)driver, words, 0));
    SetLastError(MARK);
    say("close.flag", acmDriverClose(driver, 1));
    SetLastError(MARK);
    say("close.bad", acmDriverClose((HACMDRIVER)0x1234, 0));
    SetLastError(MARK);
    say("close.null.flag", acmDriverClose(NULL, 1));
    SetLastError(MARK);
    say("close.id", acmDriverClose((HACMDRIVER)ids[0], 0));
    for (i = 3; i < 17; i++) {
        zero(words, sizeof words);
        words[0] = 72;
        words[2] = 1;
        SetLastError(MARK);
        answer("tag", acmFormatTagDetailsA(driver, words, i));
        put_value(" flags", i);
        end();
    }
    SetLastError(MARK);
    say("tag.null", acmFormatTagDetailsA(driver, NULL, 0));
    words[0] = 71;
    SetLastError(MARK);
    say("tag.short.flag", acmFormatTagDetailsA(driver, words, 0x10));
    SetLastError(MARK);
    say("tag.short.three", acmFormatTagDetailsA(driver, words, 3));
    SetLastError(MARK);
    say("tag.short.bad", acmFormatTagDetailsA((HACMDRIVER)0x1234, words, 1));
    words[0] = 72;
    words[2] = 0;
    SetLastError(MARK);
    say("tag.zero.bad", acmFormatTagDetailsA((HACMDRIVER)0x1234, words, 1));
    SetLastError(MARK);
    say("tag.three.bad", acmFormatTagDetailsA((HACMDRIVER)0x1234, words, 3));
    SetLastError(MARK);
    say("tag.flag.bad", acmFormatTagDetailsA((HACMDRIVER)0x1234, words, 0x10));
    SetLastError(MARK);
    say("suggest.bad", acmFormatSuggest((HACMDRIVER)0x1234, &plain, &plain, 50, 0));
    SetLastError(MARK);
    say("suggest.id", acmFormatSuggest((HACMDRIVER)ids[0], &plain, &plain, 50, 0));
    SetLastError(MARK);
    say("metric.null", acmMetrics(driver, 50, NULL));
    SetLastError(MARK);
    say("metric.bad.null", acmMetrics((HANDLE)0x1234, 50, NULL));
    metrics("metrics.null", NULL);
    metrics("metrics.driver", driver);
    metrics("metrics.id", ids[0]);
    metrics("metrics.converter", ids[5]);
    metrics("metrics.bad", (HANDLE)0x1234);
    acmDriverClose(driver, 0);
    metrics("metrics.closed", driver);
    SetLastError(MARK);
    say("id.closed", acmDriverID(driver, &ids[7], 0));
    SetLastError(MARK);
    say("tag.closed", acmFormatTagDetailsA(driver, words, 1));
    SetLastError(MARK);
    say("suggest.closed", acmFormatSuggest(driver, &plain, &plain, 50, 0));
}

static DWORD given_room = 50;

static void suggest(const char *name, const FORMAT *from, WORD tag, WORD channels, DWORD rate, WORD bits, DWORD flags) {
    FORMAT to;
    int i;
    for (i = 0; i < 32; i++) {
        to.words[i] = 0xCCCC;
    }
    to.words[0] = tag;
    to.words[1] = channels;
    to.words[2] = (WORD)rate;
    to.words[3] = (WORD)(rate >> 16);
    to.words[7] = bits;
    SetLastError(MARK);
    answer(name, acmFormatSuggest(NULL, (FORMAT *)from, &to, given_room, flags));
    put_value(" flags", flags);
    put_words(" format", (const BYTE *)&to, 20);
    end();
}

static void suggestions(const FORMAT *from) {
    static const WORD tags[] = {TAG_PCM, TAG_IMA, TAG_MS, 6, 0x31, 0x55};
    DWORD i;
    DWORD chosen;
    put_words("from", (const BYTE *)from, 16);
    end();
    for (i = 0; i < 6; i++) {
        for (chosen = 0; chosen < 16; chosen++) {
            suggest(" same", from, tags[i], from->words[1], 22050, tags[i] == TAG_PCM ? 16 : tags[i] == 6 ? 8 : tags[i] < 0x20 ? 4 : 0, chosen << 16);
        }
        suggest(" channels", from, tags[i], (WORD)(3 - from->words[1]), 22050, 4, 0x30000);
        suggest(" channels.three", from, tags[i], 3, 22050, 4, 0x30000);
        suggest(" channels.zero", from, tags[i], 0, 22050, 4, 0x30000);
        suggest(" rate", from, tags[i], 1, 44100, 4, 0x50000);
        suggest(" rate.zero", from, tags[i], 1, 0, 4, 0x50000);
        suggest(" bits.8", from, tags[i], 1, 22050, 8, 0x90000);
        suggest(" bits.12", from, tags[i], 1, 22050, 12, 0x90000);
        suggest(" bits.16", from, tags[i], 1, 22050, 16, 0x90000);
        suggest(" flag.100000", from, tags[i], 1, 22050, 16, 0x100000);
        suggest(" flag.1000000", from, tags[i], 1, 22050, 16, 0x1000000);
    }
}

void entry(void) {
    static const DWORD kinds[] = {0, 0x20000, 0x30000, 0x40000, 0x50000, 0x60000, 0x70000};
    static const DWORD filter[8] = {32, 1, 0, 0, 0, 0, 0, 0};
    static const DWORD short_filter[8] = {31, 1, 0, 0, 0, 0, 0, 0};
    FORMAT mono;
    FORMAT small;
    FORMAT two;
    FORMAT ima;
    FORMAT ms;
    HACMSTREAM stream = NULL;
    HACMSTREAM other = NULL;
    HANDLE event;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmedge: start\r\n");
    pcm_format(&mono, 1, 22050, 16);
    pcm_format(&small, 1, 22050, 8);
    pcm_format(&two, 2, 22050, 16);
    ima_format(&ima, 1, 22050, 512);
    ms_format(&ms, 1, 22050, 512);
    event = CreateEventA(NULL, FALSE, FALSE, NULL);
    for (i = 0; i < 7; i++) {
        made = NULL;
        SetLastError(MARK);
        answer("kind", acmStreamOpen(&made, NULL, &mono, &small, NULL, 0, 0, kinds[i]));
        put_value(" flags", kinds[i]);
        end();
        if (made != NULL) {
            acmStreamClose(made, 0);
        }
        made = NULL;
        SetLastError(MARK);
        answer("kind.bad", acmStreamOpen(&made, NULL, &mono, &small, NULL, 0x20, 0, kinds[i] == FUNCTION ? 0x60000 : kinds[i]));
        put_value(" flags", kinds[i]);
        end();
        if (made != NULL) {
            acmStreamClose(made, 0);
        }
    }
    flow("function", &mono, &small, (UPTR)heard, 0x4321, FUNCTION);
    flow("function.codec", &mono, &ima, (UPTR)heard, 0x4321, FUNCTION);
    flow("function.async", &mono, &ima, (UPTR)heard, 0x4321, FUNCTION | 2);
    flow("function.query", &mono, &ima, (UPTR)heard, 0x4321, FUNCTION | 1);
    flow("function.zero", &mono, &small, (UPTR)heard, 0, FUNCTION);
    flow("function.nokind", &mono, &small, (UPTR)heard, 0, 0);
    flow("event.zero", &mono, &ima, (UPTR)event, 0, EVENT);
    flow("async.nokind", &mono, &ima, 0x20, 0, 2);
    flow("event", &mono, &small, (UPTR)event, 0x4321, EVENT);
    flow("event.codec", &mono, &ima, (UPTR)event, 0x4321, EVENT);
    flow("event.async", &mono, &ima, (UPTR)event, 0x4321, EVENT | 2);
    SetLastError(MARK);
    say("filter", acmStreamOpen(&stream, NULL, &mono, &small, filter, 0, 0, 0));
    SetLastError(MARK);
    say("filter.short", acmStreamOpen(&stream, NULL, &mono, &small, short_filter, 0, 0, 0));
    SetLastError(MARK);
    say("filter.codec", acmStreamOpen(&stream, NULL, &mono, &ima, filter, 0, 0, 0));
    SetLastError(MARK);
    say("filter.same", acmStreamOpen(&stream, NULL, &mono, &mono, filter, 0, 0, 0));
    SetLastError(MARK);
    say("driver.bad", acmStreamOpen(&stream, (HACMDRIVER)0x1234, &mono, &small, NULL, 0, 0, 0));
    stream = NULL;
    acmStreamOpen(&stream, NULL, &mono, &small, NULL, 0, 0, 0);
    acmStreamOpen(&other, NULL, &mono, &small, NULL, 0, 0, 0);
    metrics("metrics.stream", stream);
    fill(sizeof to_bytes);
    acmStreamPrepareHeader(stream, &head, 0);
    SetLastError(MARK);
    answer("unprepare.other", acmStreamUnprepareHeader(other, &head, 0));
    put_value(" status", head.status);
    end();
    SetLastError(MARK);
    answer("unprepare.flag", acmStreamUnprepareHeader(stream, &head, 1));
    put_value(" status", head.status);
    end();
    SetLastError(MARK);
    say("unprepare.null", acmStreamUnprepareHeader(stream, NULL, 0));
    SetLastError(MARK);
    answer("unprepare", acmStreamUnprepareHeader(stream, &head, 0));
    put_value(" status", head.status);
    end();
    fill(0);
    SetLastError(MARK);
    answer("prepare.empty", acmStreamPrepareHeader(stream, &head, 0));
    put_value(" status", head.status);
    end();
    head.status = 0;
    acmStreamClose(other, 0);
    acmStreamReset(stream, 0);
    strangers("strange", (HANDLE)0x1234);
    strangers("closed", (HANDLE)other);
    drivers();
    suggestions(&mono);
    suggestions(&two);
    suggestions(&ima);
    suggestions(&ms);
    for (given_room = 14; given_room < 52; given_room += given_room == 20 ? 28 : 1) {
        put_value("room", given_room);
        end();
        suggest(" pcm", &mono, TAG_PCM, 1, 22050, 4, 0);
        suggest(" pcm.four", &mono, TAG_PCM, 1, 22050, 4, 0x80000);
        suggest(" pcm.tag", &mono, TAG_PCM, 1, 22050, 16, 0x10000);
        suggest(" pcm.ima", &mono, TAG_IMA, 1, 22050, 4, 0x10000);
        suggest(" pcm.ms", &mono, TAG_MS, 1, 22050, 4, 0x10000);
        suggest(" pcm.law", &mono, 6, 1, 22050, 4, 0x10000);
        suggest(" pcm.none", &mono, 0x7777, 1, 22050, 4, 0x10000);
        suggest(" pcm.flag", &mono, TAG_PCM, 1, 22050, 4, 0x110000);
        suggest(" ima", &ima, TAG_PCM, 1, 22050, 4, 0);
        suggest(" ima.tag", &ima, TAG_PCM, 1, 22050, 4, 0x10000);
        suggest(" ima.none", &ima, 0x7777, 1, 22050, 4, 0x10000);
        suggest(" ima.rate", &ima, TAG_PCM, 7, 44100, 4, 0x50000);
        suggest(" ms.rate", &ms, TAG_PCM, 7, 44100, 4, 0x50000);
        suggest(" ms.rate.bits", &ms, TAG_PCM, 7, 44100, 12, 0xC0000);
        suggest(" ms.bits", &ms, TAG_PCM, 7, 44100, 12, 0x80000);
    }
    put("acmedge: end\r\n");
    ExitProcess(42);
}
