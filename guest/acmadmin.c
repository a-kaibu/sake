/*
 * 音の圧縮の駆動部の管理 (msacm32 の acmDriverID・acmDriverDetailsW・acmFormatTagDetailsA/W・acmMetrics・acmDriverAddA/W・
 * acmDriverRemove) と、駆動部を決めた流れと勧めの縦断シナリオ。
 *
 * 書くもの: 引数ごとの答えと最後のエラー、Unicode の説明と形式、アプリの駆動部の手続きに届くメッセージの順と引数。ハンドルの数値は
 * 書かず、同じかどうかだけを書く。
 */
#include "acm.h"

typedef HANDLE HACMDRIVERID;
typedef BOOL(CALLBACK *DRIVERENUM)(HACMDRIVERID id, DWORD instance, DWORD support);
typedef LRESULT(CALLBACK *DRIVERPROC)(DWORD id, HANDLE driver, UINT msg, LPARAM one, LPARAM two);

IMPORT UINT WINAPI acmDriverEnum(DRIVERENUM callback, DWORD instance, DWORD flags);
IMPORT UINT WINAPI acmDriverOpen(HACMDRIVER *driver, HACMDRIVERID id, DWORD flags);
IMPORT UINT WINAPI acmDriverClose(HACMDRIVER driver, DWORD flags);
IMPORT UINT WINAPI acmDriverID(HANDLE object, HACMDRIVERID *id, DWORD flags);
IMPORT UINT WINAPI acmDriverDetailsW(HACMDRIVERID id, void *details, DWORD flags);
IMPORT UINT WINAPI acmFormatTagDetailsA(HACMDRIVER driver, void *details, DWORD flags);
IMPORT UINT WINAPI acmFormatTagDetailsW(HACMDRIVER driver, void *details, DWORD flags);
IMPORT UINT WINAPI acmDriverAddA(HACMDRIVERID *id, HANDLE instance, LPARAM param, DWORD priority, DWORD flags);
IMPORT UINT WINAPI acmDriverAddW(HACMDRIVERID *id, HANDLE instance, LPARAM param, DWORD priority, DWORD flags);
IMPORT UINT WINAPI acmDriverRemove(HACMDRIVERID id, DWORD flags);

static HACMDRIVERID ids[16];
static DWORD count;
static int quiet = 1;
static int refuse;

static void end(void) {
    put("\r\n");
}

static BOOL CALLBACK collect(HACMDRIVERID id, DWORD instance, DWORD support) {
    (void)instance;
    (void)support;
    if (count < 16) {
        ids[count] = id;
    }
    count++;
    return TRUE;
}

/* UTF-16 の文字列。ASCII でない単位は \uNNNN と書く。 */
static void wide_text(const WORD *at) {
    static const char digits[] = "0123456789abcdef";
    char piece[7];
    for (; *at != 0; at++) {
        if (*at < 0x80) {
            piece[0] = (char)*at;
            piece[1] = 0;
        } else {
            piece[0] = '\\';
            piece[1] = 'u';
            piece[2] = digits[*at >> 12];
            piece[3] = digits[*at >> 8 & 15];
            piece[4] = digits[*at >> 4 & 15];
            piece[5] = digits[*at & 15];
            piece[6] = 0;
        }
        put(piece);
    }
}

static DWORD index_of(HACMDRIVERID id) {
    DWORD i;
    for (i = 0; i < count && i < 16; i++) {
        if (ids[i] == id) {
            return i;
        }
    }
    return 0xFF;
}

static void details(DWORD at) {
    static DWORD words[450];
    DWORD i;
    zero(words, sizeof words);
    words[0] = 1800;
    SetLastError(MARK);
    answer("wide.details", acmDriverDetailsW(ids[at], words, 0));
    for (i = 0; i <= 9; i++) {
        put(i == 0 ? " " : ",");
        put_hex(i == 9 ? (DWORD)(words[i] != 0) : words[i]);
    }
    put("\r\n short=");
    wide_text((const WORD *)&words[10]);
    put("\r\n long=");
    wide_text((const WORD *)&words[26]);
    put("\r\n copyright=");
    wide_text((const WORD *)&words[90]);
    put("\r\n licensing=");
    wide_text((const WORD *)&words[130]);
    put("\r\n features=");
    wide_text((const WORD *)&words[194]);
    end();
}

static void tag(const char *name, HACMDRIVER driver, DWORD index, DWORD format, DWORD size, DWORD flags, int wide) {
    DWORD words[32];
    zero(words, sizeof words);
    words[0] = size;
    words[1] = index;
    words[2] = format;
    SetLastError(MARK);
    answer(name, wide ? acmFormatTagDetailsW(driver, words, flags) : acmFormatTagDetailsA(driver, words, flags));
    put(" ");
    put_hex(words[1]);
    put(",");
    put_hex(words[2]);
    put(",");
    put_hex(words[3]);
    put(",");
    put_hex(words[4]);
    put(",");
    put_hex(words[5]);
    put(" ");
    if (wide) {
        wide_text((const WORD *)&words[6]);
    } else {
        put((const char *)&words[6]);
    }
    end();
}

static void tags(HACMDRIVER driver, HACMDRIVER first, int wide) {
    static const DWORD formats[] = {1, 2, 6, 7, 0x11, 0x31, 0x55, 0x7777, 0};
    DWORD full = wide ? 120 : 72;
    DWORD i;
    for (i = 0; i < 9; i++) {
        tag(wide ? "wide.any" : "tag.any", NULL, 0, formats[i], full, 1, wide);
        tag(wide ? "wide.driver" : "tag.driver", driver, 0, formats[i], full, 1, wide);
        tag(wide ? "wide.largest" : "tag.largest", NULL, 0, formats[i], full, 2, wide);
        tag(wide ? "wide.largest.driver" : "tag.largest.driver", driver, 0, formats[i], full, 2, wide);
    }
    for (i = 0; i < 9; i++) {
        tag(wide ? "wide.index" : "tag.index", NULL, i, 0, full, 0, wide);
        tag(wide ? "wide.index.driver" : "tag.index.driver", first, i, 0, full, 0, wide);
    }
    tag(wide ? "wide.short" : "tag.short", driver, 0, 1, full - 1, 1, wide);
    tag(wide ? "wide.least" : "tag.least", driver, 0, 1, 24, 1, wide);
    tag(wide ? "wide.few" : "tag.few", driver, 0, 1, 20, 1, wide);
    tag(wide ? "wide.long" : "tag.long", driver, 0, 1, full + 4, 1, wide);
    tag(wide ? "wide.zero" : "tag.zero", driver, 0, 1, 0, 1, wide);
    tag(wide ? "wide.flag" : "tag.flag", driver, 0, 1, full, 3, wide);
    tag(wide ? "wide.flag.high" : "tag.flag.high", driver, 0, 1, full, 0x10, wide);
    tag(wide ? "wide.bad" : "tag.bad", (HACMDRIVER)0x1234, 0, 1, full, 1, wide);
}

static void metric(const char *name, HANDLE object, UINT which, DWORD given) {
    DWORD value = given;
    SetLastError(MARK);
    answer(name, acmMetrics(object, which, &value));
    put_value(" which", which);
    put_value(" value", value);
    end();
}

static void identify(const char *name, HANDLE object, DWORD flags) {
    HACMDRIVERID id = (HACMDRIVERID)0x55555555;
    SetLastError(MARK);
    answer(name, acmDriverID(object, &id, flags));
    put_value(" index", id == (HACMDRIVERID)0x55555555 ? 0x55555555 : id == NULL ? 0xFFFFFFFFu : index_of(id));
    end();
}

static void stream_with(const char *name, HACMDRIVER driver, const FORMAT *from, const FORMAT *to) {
    HACMSTREAM stream = NULL;
    SetLastError(MARK);
    answer(name, acmStreamOpen(&stream, driver, from, to, NULL, 0, 0, NONREALTIME));
    end();
    if (stream != NULL) {
        identify(" id.stream", stream, 0);
        acmStreamClose(stream, 0);
    }
}

static void suggest(const char *name, HACMDRIVER driver, FORMAT *from, WORD want, DWORD size, DWORD flags) {
    FORMAT to;
    int i;
    for (i = 0; i < 32; i++) {
        to.words[i] = 0xCCCC;
    }
    to.words[0] = want;
    SetLastError(MARK);
    answer(name, acmFormatSuggest(driver, from, &to, size, flags));
    put_words(" format", (const BYTE *)&to, 26);
    end();
}

static LRESULT CALLBACK procedure(DWORD id, HANDLE driver, UINT msg, LPARAM one, LPARAM two) {
    (void)driver;
    if (!quiet) {
        put_value(" message", msg);
        put_value(" id", id);
        put_value(" one", (DWORD)(one != 0));
        put_value(" two", (DWORD)(two != 0));
        end();
    }
    if (msg == (UINT)refuse) {
        return 0;
    }
    if (msg == 1 || msg == 2 || msg == 3 || msg == 4 || msg == 5 || msg == 6) {
        return msg == 3 ? 0x77 : 1;
    }
    return 8;
}

static void added(const char *name, int wide, DWORD flags, LPARAM param) {
    HACMDRIVERID id = (HACMDRIVERID)0x55555555;
    HACMDRIVER driver = NULL;
    UINT got;
    put(name);
    end();
    SetLastError(MARK);
    got = wide ? acmDriverAddW(&id, GetModuleHandleA(NULL), param, 0, flags) : acmDriverAddA(&id, GetModuleHandleA(NULL), param, 0, flags);
    answer("add", got);
    put(id == (HACMDRIVERID)0x55555555 ? " kept" : id == NULL ? " none" : " some");
    end();
    if (got != 0) {
        return;
    }
    count = 0;
    quiet = 1;
    acmDriverEnum(collect, 0, 0);
    put_value("count", count);
    put_value(" index", index_of(id));
    end();
    quiet = 0;
    SetLastError(MARK);
    answer("add.open", acmDriverOpen(&driver, id, 0));
    put(driver != NULL ? " some" : " none");
    end();
    if (driver != NULL) {
        SetLastError(MARK);
        answer("add.close", acmDriverClose(driver, 0));
        end();
    }
    SetLastError(MARK);
    answer("remove.flag", acmDriverRemove(id, 1));
    end();
    SetLastError(MARK);
    answer("remove", acmDriverRemove(id, 0));
    end();
}

void entry(void) {
    FORMAT mono;
    FORMAT wide;
    FORMAT ima;
    FORMAT ms;
    HACMDRIVER drivers[8];
    HACMSTREAM stream = NULL;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmadmin: start\r\n");
    metric("metric.first", NULL, 50, 7);
    acmDriverEnum(collect, 0, 0);
    put_value("count", count);
    end();
    pcm_format(&mono, 1, 22050, 16);
    pcm_format(&wide, 2, 22050, 16);
    ima_format(&ima, 1, 22050, 512);
    ms_format(&ms, 1, 22050, 512);
    for (i = 0; i < count && i < 8; i++) {
        drivers[i] = NULL;
        details(i);
        acmDriverOpen(&drivers[i], ids[i], 0);
        put_value("driver", i);
        end();
        identify(" id.driver", drivers[i], 0);
        identify(" id.id", ids[i], 0);
        metric(" metric.size", drivers[i], 50, 0x55555555);
        metric(" metric.filter", drivers[i], 51, 0x55555555);
        metric(" metric.support", drivers[i], 100, 0x55555555);
        metric(" metric.support.id", ids[i], 100, 0x55555555);
        metric(" metric.priority", ids[i], 101, 0x55555555);
        metric(" metric.priority.driver", drivers[i], 101, 0x55555555);
        metric(" metric.count", drivers[i], 1, 0x55555555);
        stream_with(" stream.pcm", drivers[i], &mono, &wide);
        stream_with(" stream.ima", drivers[i], &ima, &mono);
        stream_with(" stream.ms", drivers[i], &ms, &mono);
        suggest(" suggest", drivers[i], &mono, 0, 50, 0);
        suggest(" suggest.pcm", drivers[i], &mono, TAG_PCM, 50, 0x10000);
        suggest(" suggest.ima", drivers[i], &ima, TAG_PCM, 50, 0x10000);
        suggest(" suggest.ms", drivers[i], &mono, TAG_MS, 50, 0x10000);
    }
    metric("metric.filter", NULL, 51, 0x55555555);
    identify("id.null", NULL, 0);
    identify("id.flag", drivers[0], 1);
    identify("id.bad", (HANDLE)0x1234, 0);
    SetLastError(MARK);
    answer("id.noout", acmDriverID(drivers[0], NULL, 0));
    end();
    stream_with("stream.any", NULL, &ima, &mono);
    suggest("suggest.keep", NULL, &ima, 0, 50, 0);
    suggest("suggest.keep.ms", NULL, &ms, 0, 50, 0);
    suggest("suggest.pcm.18", NULL, &mono, 0, 18, 0);
    suggest("suggest.pcm.17", NULL, &mono, 0, 17, 0);
    suggest("suggest.pcm.16", NULL, &mono, 0, 16, 0);
    suggest("suggest.pcm.15", NULL, &mono, 0, 15, 0);
    suggest("suggest.tag.18", NULL, &mono, TAG_PCM, 18, 0x10000);
    suggest("suggest.tag.16", NULL, &mono, TAG_PCM, 16, 0x10000);
    suggest("suggest.ima.19", NULL, &mono, TAG_IMA, 19, 0x10000);
    suggest("suggest.ms.49", NULL, &mono, TAG_MS, 49, 0x10000);
    suggest("suggest.low", NULL, &mono, TAG_PCM, 50, 0x10001);
    SetLastError(MARK);
    answer("suggest.nullfrom", acmFormatSuggest(NULL, NULL, &wide, 50, 0));
    end();
    SetLastError(MARK);
    answer("suggest.nullto", acmFormatSuggest(NULL, &mono, NULL, 50, 0));
    end();
    ms.words[4]++;
    stream_with("stream.average", NULL, &ms, &mono);
    acmStreamOpen(&stream, NULL, &mono, &wide, NULL, 0, 0, 0);
    SetLastError(MARK);
    answer("prepare.null", acmStreamPrepareHeader(stream, NULL, 0));
    end();
    SetLastError(MARK);
    answer("convert.nullheader", acmStreamConvert(stream, NULL, 0));
    end();
    acmStreamClose(stream, 0);
    tags(drivers[0], drivers[3], 0);
    tags(drivers[0], drivers[3], 1);
    for (i = 0; i < count && i < 8; i++) {
        acmDriverClose(drivers[i], 0);
    }
    quiet = 0;
    added("added.function", 0, 3, (LPARAM)procedure);
    added("added.local", 0, 0x8 | 3, (LPARAM)procedure);
    added("added.wide", 1, 3, (LPARAM)procedure);
    refuse = 1;
    added("added.refuse.load", 0, 3, (LPARAM)procedure);
    refuse = 2;
    added("added.refuse.enable", 0, 3, (LPARAM)procedure);
    refuse = 3;
    added("added.refuse.open", 0, 3, (LPARAM)procedure);
    refuse = 0;
    added("added.null", 0, 3, 0);
    added("added.kind", 0, 0, (LPARAM)procedure);
    added("added.flag", 0, 0x103, (LPARAM)procedure);
    SetLastError(MARK);
    answer("add.noout", acmDriverAddA(NULL, GetModuleHandleA(NULL), (LPARAM)procedure, 0, 3));
    end();
    SetLastError(MARK);
    answer("remove.null", acmDriverRemove(NULL, 0));
    end();
    SetLastError(MARK);
    answer("wide.null", acmDriverDetailsW(NULL, drivers, 0));
    end();
    put("acmadmin: end\r\n");
    ExitProcess(42);
}
