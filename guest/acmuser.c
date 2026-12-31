/*
 * アプリが自分で足す音の圧縮の駆動部 (msacm32 の acmDriverAddA/W に ACM_DRIVERADDF_FUNCTION) の縦断シナリオ。
 *
 * 駆動部は形式 0x7777 (8 ビットのモノラルの各バイトを 0x5A と XOR したもの) と 8 ビットの PCM を直す。書くもの: 関数ごとの答えと
 * 最後のエラー、その間に手続きへ届くメッセージの順と引数の中身。番地とハンドルの数値は書かず、0 かどうかと同じかどうかだけを書く。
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
IMPORT UINT WINAPI acmDriverAddA(HACMDRIVERID *id, HANDLE instance, LPARAM param, DWORD priority, DWORD flags);
IMPORT UINT WINAPI acmDriverAddW(HACMDRIVERID *id, HANDLE instance, LPARAM param, DWORD priority, DWORD flags);
IMPORT UINT WINAPI acmDriverRemove(HACMDRIVERID id, DWORD flags);

#define OWN 0x7777
#define NOTSUPPORTED 8u
#define IMPOSSIBLE 0x200u
/* ACMDRIVERDETAILS の文字の欄の始め。前の欄の終わりが HICON で、幅で違う。 */
#define HEAD (36 + (DWORD)sizeof(void *))

/* 駆動部へ渡る構造体の欄。'd' は DWORD、'v' は DWORD_PTR の値、'p' は番地かハンドル。msacmdrv.h は 1 バイトに詰める。 */
#define OPEN_FIELDS "ddddddppd"
#define FORMAT_FIELDS "ddddpd"
#define SUGGEST_FIELDS "ddpdpd"
#define STREAM_FIELDS "dpppvvddvp"
#define SIZE_FIELDS "dddd"
#define HEADER_FIELDS "ddvpddvpddv"
typedef UPTR __attribute__((aligned(1))) LOOSE;
typedef DWORD __attribute__((aligned(1))) LOOSE_DWORD;

static BYTE *field_at(const void *base, const char *kinds, DWORD index) {
    const BYTE *at = base;
    DWORD i;
    for (i = 0; i < index; i++) {
        at += kinds[i] == 'd' ? 4 : sizeof(UPTR);
    }
    return (BYTE *)at;
}

static UPTR field(const void *base, const char *kinds, DWORD index) {
    const BYTE *at = field_at(base, kinds, index);
    return kinds[index] == 'd' ? *(const LOOSE_DWORD *)at : *(const LOOSE *)at;
}

static HACMDRIVERID ids[16];
static DWORD count;
static HANDLE seen_driver;
static DWORD next_open = 0x1234;
static DWORD prepared_answer = NOTSUPPORTED;
static DWORD busy;
static DWORD notified;
static DWORD load_answer = 1;
static DWORD enable_answer = 1;
static DWORD details_answer;
static DWORD size_answer;
static DWORD convert_answer;
static DWORD close_answer;
static DWORD tag_limit = 2;
static const ACMSTREAMHEADER *given_header;
static HACMSTREAM given_stream;
static DWORD last_instance;
static DWORD own_support = 1;

/* ACMSTREAMHEADER の後ろの、管理が使う欄。番地は 0 かどうかと、流れと同じかどうかだけを書く。 */
static void put_reserved(const ACMSTREAMHEADER *header);

static void end(void) {
    put("\r\n");
}

static BOOL CALLBACK collect(HACMDRIVERID id, UPTR instance, DWORD support) {
    (void)instance;
    if (count < 16) {
        ids[count] = id;
    }
    put_value("  enumerated", count);
    put_value(" support", support);
    end();
    count++;
    return TRUE;
}

static void own_format(FORMAT *format, WORD tag, DWORD rate) {
    int i;
    for (i = 0; i < 32; i++) {
        format->words[i] = 0;
    }
    format->words[0] = tag;
    format->words[1] = 1;
    format->words[2] = (WORD)rate;
    format->words[4] = (WORD)rate;
    format->words[6] = 1;
    format->words[7] = 8;
}

static int ours(const WORD *words, WORD tag) {
    return words[0] == tag && words[1] == 1 && words[7] == 8;
}

/* 欄の並び。番地は 0 かどうかだけを書く。 */
static void words_of(const char *name, const void *base, const char *kinds) {
    DWORD i;
    put(name);
    for (i = 0; kinds[i] != 0; i++) {
        put(i == 0 ? "=" : ",");
        if (kinds[i] == 'p') {
            put(field(base, kinds, i) == 0 ? "null" : "address");
        } else {
            put_hex((DWORD)field(base, kinds, i));
        }
    }
}

/* ACMSTREAMHEADER の後ろの欄。32 ビットは語の種類が分かっているので番地を伏せて書く。x64 は 15 語のそれぞれが何の値かを書く。 */
static void put_reserved(const ACMSTREAMHEADER *header) {
    const DWORD *words = header->reserved;
    if (sizeof(void *) == 4) {
        words_of(" kept", words, "dpdddppdpd");
        put(words[5] == 0 ? " none" : words[5] == (DWORD)(UPTR)given_stream ? " stream" : " other");
    } else {
        DWORD i;
        put(" kept");
        for (i = 0; i < 15; i++) {
            put(i == 0 ? "=" : ",");
            if (words[i] == 0) {
                put("0");
            } else if (words[i] == (DWORD)(UPTR)given_stream) {
                put("stream");
            } else if (words[i] == (DWORD)(UPTR)header->source) {
                put("from");
            } else if (words[i] == (DWORD)(UPTR)header->target) {
                put("to");
            } else if (words[i] < 0x10000) {
                put_hex(words[i]);
            } else {
                put("other");
            }
        }
    }
}

static void wide_copy(WORD *to, const char *from) {
    while (*from != 0) {
        *to++ = (BYTE)*from++;
    }
    *to = 0;
}

static LRESULT describe(DWORD *words) {
    DWORD i;
    for (i = 1; i < words[0] / 4; i++) {
        words[i] = 0;
    }
    words[1] = 0x63647561;
    words[3] = 0x000100FF;
    words[4] = 0x03320000;
    words[5] = 0x01000000;
    words[6] = own_support;
    words[7] = 2;
    wide_copy((WORD *)((BYTE *)words + HEAD), "XOR8");
    wide_copy((WORD *)((BYTE *)words + HEAD + 64), "XOR 8 test codec");
    return 0;
}

static LRESULT describe_tag(DWORD *words, DWORD flags) {
    DWORD at = (flags & 15) == 0 ? words[1] : (flags & 15) == 1 ? (words[2] == 1 ? 0 : words[2] == OWN ? 1 : 2) : 1;
    if (at > 1) {
        return IMPOSSIBLE;
    }
    words[1] = at;
    words[2] = at == 0 ? 1 : OWN;
    words[3] = at == 0 ? 16 : 18;
    words[4] = 1;
    words[5] = 1;
    wide_copy((WORD *)&words[6], at == 0 ? "PCM" : "XOR 8");
    return 0;
}

static void put_wide(const char *name, const WORD *text) {
    char letter[2] = {0, 0};
    put(name);
    put("=\"");
    while (*text != 0) {
        letter[0] = (char)*text++;
        put(letter);
    }
    put("\"");
}

/* 別名は実行ファイルの小文字の道筋。置いた場所で変わるので、完全な名前かと、最後の名前だけを書く。 */
static void put_place(const WORD *text) {
    const WORD *tail = text;
    const WORD *next;
    for (next = text; *next != 0; next++) {
        if (*next == '\\') {
            tail = next + 1;
        }
    }
    put(text[0] >= 'a' && text[0] <= 'z' && text[1] == ':' && text[2] == '\\' ? " rooted" : " relative");
    put_wide(" alias", tail);
}

static LRESULT CALLBACK procedure(UPTR id, HANDLE driver, UINT msg, LPARAM one, LPARAM two) {
    DWORD *first = (DWORD *)one;
    DWORD *second = (DWORD *)two;
    LRESULT answer_value = msg >= 0x4000 ? (LRESULT)NOTSUPPORTED : 0;
    DWORD i;
    busy++;
    if (msg >= 0x604C && msg <= 0x6052) {
        if (msg != 0x604C) {
            put((DWORD)one == last_instance ? "  same" : "  other");
        }
        last_instance = (DWORD)one;
    }
    put_value("  message", msg);
    put_value(" depth", busy);
    put_value(" id", (DWORD)id);
    put(driver == NULL ? " driver=null" : msg == 1 ? " driver=loaded" : driver == seen_driver ? " driver=same" : " driver=new");
    seen_driver = driver;
    switch (msg) {
    case 1:
    case 2:
    case 5:
    case 6:
        put(one == 0 ? " one=null" : " one=address");
        put(two == 0 ? " two=null" : " two=address");
        answer_value = (LRESULT)(msg == 1 ? load_answer : msg == 2 ? enable_answer : 1);
        break;
    case 3:
        put(one == 0 ? " one=null" : " one=address");
        if (two != 0) {
            words_of(" open", second, OPEN_FIELDS);
            put_wide(" section", (const WORD *)field(second, OPEN_FIELDS, 6));
            put_place((const WORD *)field(second, OPEN_FIELDS, 7));
        }
        answer_value = (LRESULT)next_open;
        break;
    case 4:
        put(one == 0 ? " one=null" : " one=address");
        put(two == 0 ? " two=null" : " two=address");
        answer_value = 1;
        break;
    case 0x600A:
        put_value(" size", first[0]);
        put_value(" two", (DWORD)(UPTR)two);
        answer_value = details_answer != 0 ? (LRESULT)details_answer : describe(first);
        break;
    case 0x6019:
        if ((two & 15) == 0) {
            words_of(" tag", first, "ddd");
        } else {
            put_value(" tag", first[0]);
            put_value(" number", first[2]);
        }
        put_value(" flags", (DWORD)(UPTR)two);
        answer_value = first[1] >= tag_limit && ((UPTR)two & 15) == 0 ? (LRESULT)IMPOSSIBLE : describe_tag(first, (DWORD)(UPTR)two);
        break;
    case 0x601A:
        words_of(" format", first, FORMAT_FIELDS);
        put_value(" flags", (DWORD)(UPTR)two);
        break;
    case 0x601B:
        words_of(" suggest", first, SUGGEST_FIELDS);
        put_words(" from", (const BYTE *)field(first, SUGGEST_FIELDS, 2), 9);
        put_words(" to", (const BYTE *)field(first, SUGGEST_FIELDS, 4), 9);
        put_value(" two", (DWORD)(UPTR)two);
        if (ours((const WORD *)field(first, SUGGEST_FIELDS, 2), OWN) && field(first, SUGGEST_FIELDS, 5) >= 16) {
            FORMAT plain;
            own_format(&plain, 1, ((const WORD *)field(first, SUGGEST_FIELDS, 2))[2]);
            for (i = 0; i < 8; i++) {
                ((WORD *)field(first, SUGGEST_FIELDS, 4))[i] = plain.words[i];
            }
            answer_value = 0;
        } else {
            answer_value = IMPOSSIBLE;
        }
        break;
    case 0x604C:
        words_of(" stream", first, STREAM_FIELDS);
        put_words(" from", (const BYTE *)field(first, STREAM_FIELDS, 1), 9);
        put_words(" to", (const BYTE *)field(first, STREAM_FIELDS, 2), 8);
        put(two == 0 ? " two=null" : " two=address");
        if (ours((const WORD *)field(first, STREAM_FIELDS, 1), OWN) && ours((const WORD *)field(first, STREAM_FIELDS, 2), 1) && ((const WORD *)field(first, STREAM_FIELDS, 1))[2] == ((const WORD *)field(first, STREAM_FIELDS, 2))[2]) {
            *(LOOSE *)field_at(first, STREAM_FIELDS, 8) = 0x5A;
            answer_value = 0;
        } else {
            answer_value = IMPOSSIBLE;
        }
        break;
    case 0x604D:
    case 0x6050:
        words_of(" stream", first, STREAM_FIELDS);
        put_value(" two", (DWORD)(UPTR)two);
        answer_value = (LRESULT)close_answer;
        break;
    case 0x604E:
        words_of(" stream", first, STREAM_FIELDS);
        words_of(" size", second, SIZE_FIELDS);
        if ((second[1] & 15) == 0) {
            second[3] = second[2];
        } else {
            second[2] = second[3];
        }
        answer_value = (LRESULT)size_answer;
        break;
    case 0x604F:
    case 0x6051:
    case 0x6052:
        words_of(" stream", first, STREAM_FIELDS);
        words_of(" header", second, HEADER_FIELDS);
        put_reserved((const ACMSTREAMHEADER *)second);
        put((const void *)second == (const void *)given_header ? " given" : " copied");
        if (msg == 0x604F) {
            ACMSTREAMHEADER *header = (ACMSTREAMHEADER *)second;
            DWORD length = header->source_length < header->target_length ? header->source_length : header->target_length;
            for (i = 0; i < length; i++) {
                header->target[i] = header->source[i] ^ (BYTE)field(first, STREAM_FIELDS, 8);
            }
            header->source_used = length;
            header->target_used = length;
            answer_value = (LRESULT)convert_answer;
        } else {
            answer_value = (LRESULT)prepared_answer;
        }
        break;
    default:
        put(one == 0 ? " one=null" : one == -1 ? " one=minus" : " one=other");
        notified = (DWORD)one;
        put(two == 0 ? " two=null" : " two=other");
        break;
    }
    put_value(" answer", (DWORD)answer_value);
    end();
    busy--;
    SetLastError(0x777);
    return answer_value;
}

/* 番地の違う、同じ駆動部。 */
static LRESULT CALLBACK twin(UPTR id, HANDLE driver, UINT msg, LPARAM one, LPARAM two) {
    put("  twin");
    return procedure(id, driver, msg, one, two);
}

static void said(const char *name, UINT got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put_value(" error", error);
    end();
    SetLastError(MARK);
}

/* acmDriverRemove が駆動部を外したときと、NULL のウィンドウを足したときの最後のエラーは、Windows の答えが実行ごとに変わる (0・手続きが
 * 残した 0x777・0x36B7)。その値のときは unsettled と書く。 */
static void unsettled(const char *name, UINT got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    if (error == 0 || error == 0x777 || error == 0x36B7) {
        put(" error=unsettled");
    } else {
        put_value(" error", error);
    }
    end();
    SetLastError(MARK);
}

static void header_of(const ACMSTREAMHEADER *header) {
    put_value("   status", header->status);
    put_value(" used", header->source_used);
    put_value(" wrote", header->target_used);
    put_reserved(header);
    end();
}

static void flow(const char *name, HACMDRIVER driver, DWORD flags, DWORD instance) {
    static BYTE from_bytes[6] = {0x5A, 0x5B, 0x00, 0xFF, 0x1A, 0x7A};
    BYTE to_bytes[8] = {0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE, 0xEE};
    ACMSTREAMHEADER header;
    HACMSTREAM stream = NULL;
    HACMDRIVERID id = NULL;
    FORMAT from;
    FORMAT to;
    DWORD size = 0;
    UINT got;
    put("-- ");
    put(name);
    end();
    own_format(&from, OWN, 8000);
    own_format(&to, 1, 8000);
    SetLastError(MARK);
    said("open", acmStreamOpen(&stream, driver, &from, &to, NULL, 0, instance, flags));
    if (stream == NULL) {
        return;
    }
    given_stream = stream;
    given_header = &header;
    said("id", acmDriverID(stream, &id, 0));
    said("size", acmStreamSize(stream, 6, &size, 0));
    put_value(" size", size);
    end();
    said("size.back", acmStreamSize(stream, 9, &size, 1));
    put_value(" size", size);
    end();
    said("size.zero", acmStreamSize(stream, 0, &size, 0));
    zero(&header, sizeof header);
    header.size = sizeof header;
    header.user = 0x11;
    header.source = from_bytes;
    header.source_length = 6;
    header.source_user = 0x22;
    header.target = to_bytes;
    header.target_length = 8;
    header.target_user = 0x33;
    said("unprepared", acmStreamConvert(stream, &header, 0));
    said("prepare", acmStreamPrepareHeader(stream, &header, 0));
    header_of(&header);
    said("convert", acmStreamConvert(stream, &header, 4));
    header_of(&header);
    put_words("   bytes", to_bytes, 4);
    end();
    header.source_length = 3;
    said("convert.few", acmStreamConvert(stream, &header, 0x34));
    header_of(&header);
    said("reset", acmStreamReset(stream, 0));
    got = acmStreamClose(stream, 0);
    said("close.early", got);
    if (got == 0) {
        return;
    }
    said("unprepare.changed", acmStreamUnprepareHeader(stream, &header, 0));
    put_value("   length", header.source_length);
    end();
    header.source_length = 6;
    said("unprepare", acmStreamUnprepareHeader(stream, &header, 0));
    header_of(&header);
    said("close", acmStreamClose(stream, 0));
}

/* 手続きが断る流れ。 */
static void failing(HACMDRIVER driver) {
    static BYTE bytes[8];
    ACMSTREAMHEADER header;
    HACMSTREAM stream = NULL;
    FORMAT from;
    FORMAT to;
    DWORD size = 0x55555555;
    put("-- failing\r\n");
    own_format(&from, OWN, 8000);
    own_format(&to, 1, 11025);
    SetLastError(MARK);
    said("open.rate", acmStreamOpen(&stream, driver, &from, &to, NULL, 0, 0, 0));
    said("open.rate.any", acmStreamOpen(&stream, NULL, &from, &to, NULL, 0, 0, 0));
    own_format(&to, 5, 8000);
    said("open.tag", acmStreamOpen(&stream, driver, &from, &to, NULL, 0, 0, 0));
    said("open.tag.any", acmStreamOpen(&stream, NULL, &from, &to, NULL, 0, 0, 0));
    own_format(&from, 1, 8000);
    pcm_format(&to, 1, 8000, 16);
    said("open.pcm", acmStreamOpen(&stream, driver, &from, &to, NULL, 0, 0, 0));
    said("open.pcm.any", acmStreamOpen(&stream, NULL, &from, &to, NULL, 0, 0, 0));
    put(stream == NULL ? " null\r\n" : " made\r\n");
    said("close", acmStreamClose(stream, 0));
    own_format(&from, OWN, 8000);
    own_format(&to, 1, 8000);
    said("open", acmStreamOpen(&stream, driver, &from, &to, NULL, 0, 0, 4));
    given_stream = stream;
    given_header = &header;
    zero(&header, sizeof header);
    header.size = sizeof header;
    header.source = bytes;
    header.source_length = 4;
    header.target = bytes + 4;
    header.target_length = 4;
    size_answer = IMPOSSIBLE;
    said("size", acmStreamSize(stream, 6, &size, 0));
    put_value(" size", size);
    end();
    said("prepare.size", acmStreamPrepareHeader(stream, &header, 0));
    header_of(&header);
    size_answer = 0;
    prepared_answer = 11;
    said("prepare.refused", acmStreamPrepareHeader(stream, &header, 0));
    header_of(&header);
    prepared_answer = NOTSUPPORTED;
    said("prepare", acmStreamPrepareHeader(stream, &header, 0));
    said("prepare.again", acmStreamPrepareHeader(stream, &header, 0));
    said("convert.flag", acmStreamConvert(stream, &header, 0x40));
    header_of(&header);
    convert_answer = IMPOSSIBLE;
    said("convert.refused", acmStreamConvert(stream, &header, 0));
    header_of(&header);
    convert_answer = 0;
    said("convert", acmStreamConvert(stream, &header, 0));
    convert_answer = IMPOSSIBLE;
    said("convert.refused", acmStreamConvert(stream, &header, 4));
    header_of(&header);
    convert_answer = 0;
    prepared_answer = 11;
    said("unprepare.refused", acmStreamUnprepareHeader(stream, &header, 0));
    header_of(&header);
    prepared_answer = NOTSUPPORTED;
    said("unprepare", acmStreamUnprepareHeader(stream, &header, 0));
    header_of(&header);
    close_answer = IMPOSSIBLE;
    said("close.refused", acmStreamClose(stream, 0));
    close_answer = 0;
    said("close", acmStreamClose(stream, 0));
}

static void suggested(const char *name, HACMDRIVER driver, WORD tag, DWORD flags, DWORD size) {
    FORMAT from;
    FORMAT to;
    int i;
    own_format(&from, tag, 8000);
    for (i = 0; i < 32; i++) {
        to.words[i] = 0xCCCC;
    }
    to.words[0] = 1;
    SetLastError(MARK);
    said(name, acmFormatSuggest(driver, &from, &to, size, flags));
    put_words("   format", (const BYTE *)&to, 9);
    end();
}

static void tagged(const char *name, HACMDRIVER driver, DWORD index, DWORD tag, DWORD flags) {
    DWORD words[20];
    zero(words, sizeof words);
    words[0] = 72;
    words[1] = index;
    words[2] = tag;
    SetLastError(MARK);
    said(name, acmFormatTagDetailsA(driver, words, flags));
    words_of("   tag", words, "dddddd");
    put(" ");
    put((const char *)&words[6]);
    end();
}

static void measured(const char *name, HANDLE object, UINT which) {
    DWORD value = 0x55555555;
    SetLastError(MARK);
    said(name, acmMetrics(object, which, &value));
    put_value("   which", which);
    put_value(" value", value);
    end();
}

/* Windows に入っている変換の流れでの、頭の後ろの欄。 */
static void built_in(WORD bits) {
    static BYTE from_bytes[512];
    static BYTE to_bytes[1024];
    ACMSTREAMHEADER header;
    HACMSTREAM stream = NULL;
    FORMAT from;
    FORMAT to;
    put_value("-- built in", bits);
    end();
    own_format(&from, 1, 8000);
    if (bits == 4) {
        ima_format(&to, 1, 8000, 256);
        pcm_format(&from, 1, 8000, 16);
    } else {
        pcm_format(&to, 1, 8000, bits);
    }
    SetLastError(MARK);
    said("open", acmStreamOpen(&stream, NULL, &from, &to, NULL, 0, 0, 0));
    given_stream = stream;
    zero(&header, sizeof header);
    header.size = sizeof header;
    header.source = from_bytes;
    header.source_length = 512;
    header.target = to_bytes;
    header.target_length = 1024;
    said("prepare", acmStreamPrepareHeader(stream, &header, 0));
    header_of(&header);
    said("convert", acmStreamConvert(stream, &header, 4));
    header_of(&header);
    header.source_length = 100;
    header.target_length = 200;
    said("unprepare.changed", acmStreamUnprepareHeader(stream, &header, 0));
    header_of(&header);
    put_value("   lengths", header.source_length);
    put_value(" ", header.target_length);
    end();
    said("unprepare", acmStreamUnprepareHeader(stream, &header, 0));
    said("close", acmStreamClose(stream, 0));
}

static void added(const char *name, HACMDRIVERID *id, HANDLE instance, LPARAM param, DWORD priority, DWORD flags) {
    if (id != NULL) {
        *id = (HACMDRIVERID)0x55555555;
    }
    SetLastError(MARK);
    if (flags == 4) {
        unsettled(name, acmDriverAddA(id, instance, param, priority, flags));
    } else {
        said(name, acmDriverAddA(id, instance, param, priority, flags));
    }
    if (id != NULL) {
        put_value("   flags", flags);
        put(*id == NULL ? " null" : *id == (HACMDRIVERID)0x55555555 ? " kept" : " made");
        end();
        if (*id != NULL && *id != (HACMDRIVERID)0x55555555) {
            unsettled("   remove", acmDriverRemove(*id, 0));
        }
    }
}

static void whole(int wide, DWORD flags) {
    HACMDRIVERID id = NULL;
    HACMDRIVERID back = NULL;
    HACMDRIVER driver = NULL;
    HACMDRIVER again = NULL;
    static DWORD details[450];
    DWORD i;
    put_value("==== wide", (DWORD)wide);
    put_value(" flags", flags);
    end();
    SetLastError(MARK);
    said("add", wide ? acmDriverAddW(&id, GetModuleHandleA(NULL), (LPARAM)procedure, 0, flags) : acmDriverAddA(&id, GetModuleHandleA(NULL), (LPARAM)procedure, 0, flags));
    if (id == NULL) {
        put("none\r\n");
        return;
    }
    count = 0;
    said("enum", acmDriverEnum(collect, 0, 0));
    for (i = 0; i < count && i < 16; i++) {
        if (ids[i] == id) {
            put_value(" place", i);
            end();
        }
    }
    zero(details, sizeof details);
    details[0] = HEAD + 1760;
    said("details", acmDriverDetailsW(id, details, 0));
    words_of("   details", details, "dddddddddv");
    end();
    zero(details, sizeof details);
    details[0] = HEAD + 880;
    said("details.a", acmDriverDetailsA(id, details, 0));
    words_of("   details", details, "dddddddddv");
    put(" ");
    put((const char *)details + HEAD);
    end();
    measured("priority", id, 101);
    measured("support", id, 100);
    measured("count", NULL, 1);
    measured("local", NULL, 21);
    said("driver", acmDriverOpen(&driver, id, 0));
    said("driver.again", acmDriverOpen(&again, id, 0));
    put(driver == again ? " same\r\n" : " other\r\n");
    said("driver.id", acmDriverID(driver, &back, 0));
    put(back == id ? " same\r\n" : " other\r\n");
    measured("largest", driver, 50);
    measured("largest.all", NULL, 50);
    tagged("tag.0", driver, 0, 0, 0);
    tagged("tag.1", driver, 1, 0, 0);
    tagged("tag.2", driver, 2, 0, 0);
    tagged("tag.own", driver, 0, OWN, 1);
    tagged("tag.own.any", NULL, 0, OWN, 1);
    tagged("tag.pcm.any", NULL, 0, 1, 1);
    tagged("tag.largest", driver, 0, 0, 2);
    suggested("suggest", driver, OWN, 0, 18);
    suggested("suggest.any", NULL, OWN, 0, 18);
    suggested("suggest.any.long", NULL, OWN, 0, 50);
    suggested("suggest.tag", driver, OWN, 0x10000, 18);
    suggested("suggest.pcm", driver, 1, 0, 18);
    flow("instance", driver, 0, 0x4321);
    flow("driver", driver, 0, 0);
    flow("any", NULL, 0, 0);
    flow("query", driver, 1, 0);
    flow("async", driver, 2, 0);
    flow("async.any", NULL, 2, 0);
    prepared_answer = 0;
    flow("prepared", driver, 0, 0);
    prepared_answer = NOTSUPPORTED;
    if (!wide && flags == 3) {
        flow("query.any", NULL, 1, 0);
        failing(driver);
        suggested("suggest.short", driver, OWN, 0, 17);
        suggested("suggest.tag.short", driver, OWN, 0x10000, 15);
        suggested("suggest.rate", driver, OWN, 0x40000, 18);
        said("driver.close.flag", acmDriverClose(driver, 1));
        said("details.flag", acmDriverDetailsW(id, details, 1));
        measured("priority.driver", driver, 101);
        measured("filters", driver, 51);
        count = 0;
        said("enum.global", acmDriverEnum(collect, 0, 0x40000000u));
    }
    said("remove.open", acmDriverRemove(id, 0));
    said("driver.close", acmDriverClose(again, 0));
    said("driver.close", acmDriverClose(driver, 0));
    unsettled("remove.flag", acmDriverRemove(id, 1));
    said("remove", acmDriverRemove(id, 0));
    count = 0;
    said("enum.after", acmDriverEnum(collect, 0, 0));
}

/* いくつも足したときの並びと、順の番号と、同じ形式を扱う駆動部の選ばれ方。 */
static void refusals(void) {
    static const DWORD answers[][5] = {{0, 1, 0, 2, 0x1234}, {1, 0, 0, 2, 0x1234}, {1, 1, 8, 2, 0x1234}, {1, 1, 0, 2, 0}};
    HACMDRIVERID id;
    HACMDRIVER driver;
    DWORD i;
    for (i = 0; i < 4; i++) {
        load_answer = answers[i][0];
        enable_answer = answers[i][1];
        details_answer = answers[i][2];
        tag_limit = answers[i][3];
        next_open = answers[i][4];
        added("add.refused", &id, GetModuleHandleA(NULL), (LPARAM)procedure, 0, 3);
    }
    tag_limit = 2;
    next_open = 0x1234;
    id = NULL;
    said("add", acmDriverAddA(&id, GetModuleHandleA(NULL), (LPARAM)procedure, 0, 3));
    put(notified == (DWORD)(UPTR)id ? "notified id\r\n" : notified == (DWORD)(UPTR)procedure ? "notified procedure\r\n" : "notified other\r\n");
    next_open = 0;
    driver = (HACMDRIVER)0x55555555;
    said("driver.refused", acmDriverOpen(&driver, id, 0));
    put(driver == NULL ? " null\r\n" : driver == (HACMDRIVER)0x55555555 ? " kept\r\n" : " made\r\n");
    flow("refused", NULL, 0, 0);
    next_open = 0x5678;
    said("driver.other", acmDriverOpen(&driver, id, 0));
    tagged("tag.other", driver, 0, OWN, 1);
    suggested("suggest.other", driver, OWN, 0x10000, 18);
    flow("other", driver, 0, 0);
    said("driver.close", acmDriverClose(driver, 0));
    next_open = 0x1234;
    details_answer = 8;
    {
        static DWORD details[450];
        details[0] = HEAD + 1760;
        said("details.refused", acmDriverDetailsW(id, details, 0));
        put_value("  size", details[0]);
        details[0] = 40;
        details_answer = 0;
        said("details.small", acmDriverDetailsW(id, details, 0));
        put_value("  size", details[0]);
        details[0] = 40;
        said("details.a.small", acmDriverDetailsA(id, details, 0));
        put_value("  size", details[0]);
        end();
    }
    unsettled("remove", acmDriverRemove(id, 0));
}

static void several(void) {
    static const DWORD kinds[] = {3, 0xB, 3, 0xB, 3, 0xB};
    static const char *const names[] = {" local.1", " global.1", " local.2", " global.2", " local.3", " global.3"};
    HACMDRIVERID mine[6];
    DWORD i;
    DWORD at;
    put("-- several\r\n");
    for (i = 0; i < 6; i++) {
        next_open = 0x1001 + i;
        SetLastError(MARK);
        said("add", acmDriverAddA(&mine[i], GetModuleHandleA(NULL), (LPARAM)(i < 2 || i > 3 ? (UPTR)procedure : (UPTR)twin), 0, kinds[i]));
    }
    next_open = 0x2000;
    count = 0;
    said("enum", acmDriverEnum(collect, 0, 0));
    for (i = 0; i < count && i < 16; i++) {
        for (at = 0; at < 6; at++) {
            if (ids[i] == mine[at]) {
                put_value("place", i);
                put(names[at]);
                end();
                measured(" priority", ids[i], 101);
            }
        }
    }
    for (i = 1; i <= 7; i++) {
        measured("count", NULL, i);
    }
    for (i = 20; i <= 27; i++) {
        measured("count", NULL, i);
    }
    tagged("tag.own", NULL, 0, OWN, 1);
    tagged("tag.pcm", NULL, 0, 1, 1);
    tagged("tag.own.largest", NULL, 0, OWN, 2);
    tagged("tag.largest", NULL, 0, 0, 2);
    tagged("tag.pcm.largest", NULL, 0, 1, 2);
    suggested("suggest", NULL, OWN, 0, 50);
    suggested("suggest.tag", NULL, OWN, 0x10000, 50);
    suggested("suggest.pcm", NULL, 1, 0, 50);
    suggested("suggest.pcm.tag", NULL, 1, 0x10000, 50);
    flow("any", NULL, 0, 0);
    /* 全てのプロセスの駆動部が二つあるときにそれを外すと、呼び手のプロセスが異常終了する。残りはプロセスの終わりに片付く。 */
    unsettled("remove", acmDriverRemove(mine[0], 0));
}

/* 元と先の種類の組ごとの、開く相手。`support` は駆動部の説明の fdwSupport。 */
static void openings(DWORD support) {
    static const WORD tags[][2] = {{OWN, 1}, {OWN, 5}, {5, 1}, {5, OWN}, {1, OWN}, {1, 5}, {5, 6}, {OWN, OWN}, {1, 1}, {5, 5}, {7, OWN}, {OWN, 7}, {0, 1}, {OWN, 0}};
    HACMDRIVERID id = NULL;
    HACMDRIVER driver = NULL;
    DWORD i;
    int k;
    put_value("-- openings", support);
    end();
    own_support = support;
    SetLastError(MARK);
    said("add", acmDriverAddA(&id, GetModuleHandleA(NULL), (LPARAM)procedure, 0, 3));
    said("driver", acmDriverOpen(&driver, id, 0));
    for (k = 0; k < 2; k++) {
        for (i = 0; i < sizeof tags / sizeof tags[0]; i++) {
            FORMAT from;
            FORMAT to;
            own_format(&from, tags[i][0], 8000);
            own_format(&to, tags[i][1], tags[i][0] == tags[i][1] ? 11025 : 8000);
            put(k == 0 ? "any" : "own");
            put_value(" from", tags[i][0]);
            put_value(" to", tags[i][1]);
            end();
            SetLastError(MARK);
            said("query", acmStreamOpen(NULL, k == 0 ? NULL : driver, &from, &to, NULL, 0, 0, 1));
        }
    }
    said("close", acmDriverClose(driver, 0));
    unsettled("remove", acmDriverRemove(id, 0));
    own_support = 1;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmuser: start\r\n");
    whole(0, 3);
    whole(1, 3);
    whole(0, 0x40000003u);
    whole(0, 0xB);
    next_open = 0;
    whole(0, 3);
    next_open = 0x1234;
    {
        static const DWORD kinds[] = {0, 3, 5, 6, 7, 0x10, 0x13, 0x80000003u};
        HACMDRIVERID id;
        DWORD i;
        for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
            added("add.kind", &id, GetModuleHandleA(NULL), (LPARAM)((kinds[i] & 7) == 3 ? (UPTR)procedure : (UPTR)"no such driver"), 0, kinds[i]);
        }
        added("add.null", &id, GetModuleHandleA(NULL), 0, 0, 3);
        added("add.null.name", &id, GetModuleHandleA(NULL), 0, 0, 1);
        added("add.null.window", &id, GetModuleHandleA(NULL), 0, 0, 4);
        added("add.noid", NULL, GetModuleHandleA(NULL), (LPARAM)procedure, 0, 3);
        added("add.noinstance", &id, NULL, (LPARAM)procedure, 0, 3);
        added("add.priority", &id, GetModuleHandleA(NULL), (LPARAM)procedure, 2, 3);
        said("remove.null", acmDriverRemove(NULL, 0));
        said("remove.bad", acmDriverRemove((HACMDRIVERID)0x1234, 0));
        count = 0;
        said("enum.built", acmDriverEnum(collect, 0, 0));
    }
    refusals();
    openings(1);
    openings(2);
    openings(3);
    built_in(8);
    built_in(16);
    built_in(4);
    several();
    put("acmuser: end\r\n");
    ExitProcess(42);
}
