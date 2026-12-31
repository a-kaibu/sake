/*
 * 音の圧縮の流れの、開く・問う・頭を用意する・戻す・閉じるの答えの行列 (msacm32 の acmStreamOpen・acmStreamSize・
 * acmStreamPrepareHeader・acmStreamUnprepareHeader・acmStreamConvert・acmStreamReset・acmStreamClose・acmFormatSuggest・acmMetrics)。
 *
 * 書くもの: 旗・NULL・大きさの外れた引数ごとの答えと最後のエラー、頭の印の移り変わり、形式の勧め。
 */
#include "acm.h"

static BYTE source[1024];
static BYTE target[4096];

static void end(void) {
    put("\r\n");
}

static void copy_format(FORMAT *to, const FORMAT *from) {
    int i;
    for (i = 0; i < 32; i++) {
        to->words[i] = from->words[i];
    }
}

static void put_format(const FORMAT *format) {
    put_words(" format", (const BYTE *)format, 10);
}

static void suggest(const char *name, FORMAT *from, WORD tag, WORD channels, DWORD rate, WORD bits, DWORD flags, DWORD size) {
    FORMAT to;
    UINT got;
    base_format(&to, tag, channels, rate, bits, 0, 0, 0);
    SetLastError(MARK);
    got = acmFormatSuggest(NULL, from, &to, size, flags << 16);
    answer(name, got);
    put_value(" flags", flags);
    put_format(&to);
    end();
}

static void suggests(const char *name, FORMAT *from) {
    suggest(name, from, 0, 0, 0, 0, 0, 18);
    suggest(name, from, TAG_PCM, 0, 0, 0, 1, 18);
    suggest(name, from, TAG_PCM, 1, 0, 0, 3, 18);
    suggest(name, from, TAG_PCM, 2, 0, 0, 3, 18);
    suggest(name, from, TAG_PCM, 0, 44100, 0, 5, 18);
    suggest(name, from, TAG_PCM, 0, 0, 8, 9, 18);
    suggest(name, from, TAG_PCM, 0, 0, 16, 9, 18);
    suggest(name, from, TAG_PCM, 2, 44100, 16, 15, 18);
    suggest(name, from, TAG_IMA, 0, 0, 0, 1, 20);
    suggest(name, from, TAG_MS, 0, 0, 0, 1, 50);
    suggest(name, from, 0x55, 0, 0, 0, 1, 50);
    suggest(name, from, 0x7777, 0, 0, 0, 1, 50);
}

static void metric(const char *name, HANDLE object, UINT which) {
    DWORD value = 0x55555555;
    SetLastError(MARK);
    answer(name, acmMetrics(object, which, &value));
    put_value(" which", which);
    put_value(" value", value);
    end();
}

static void open(const char *name, const FORMAT *from, const FORMAT *to, DWORD callback, DWORD flags) {
    HACMSTREAM stream = (HACMSTREAM)0x55555555;
    SetLastError(MARK);
    answer(name, acmStreamOpen(&stream, NULL, from, to, NULL, callback, 0, flags));
    put(stream == (HACMSTREAM)0x55555555 ? " kept" : stream == NULL ? " none" : " some");
    end();
    if (stream != (HACMSTREAM)0x55555555 && stream != NULL) {
        acmStreamClose(stream, 0);
    }
}

static void put_header(const char *name, UINT got, const ACMSTREAMHEADER *header) {
    answer(name, got);
    put_value(" status", header->status);
    put_value(" used", header->source_used);
    put_value(" wrote", header->target_used);
    end();
}

void entry(void) {
    FORMAT mono;
    FORMAT wide;
    FORMAT eight;
    FORMAT ima;
    FORMAT ms;
    FORMAT odd;
    HACMSTREAM stream = NULL;
    HACMSTREAM second = NULL;
    ACMSTREAMHEADER header;
    DWORD size;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("acmstream: start\r\n");
    for (i = 0; i < sizeof source; i++) {
        source[i] = (BYTE)(i * 3);
    }
    pcm_format(&mono, 1, 22050, 16);
    pcm_format(&wide, 2, 44100, 16);
    pcm_format(&eight, 1, 11025, 8);
    ima_format(&ima, 1, 22050, 256);
    ms_format(&ms, 2, 44100, 1024);

    suggests("suggest.mono", &mono);
    suggests("suggest.eight", &eight);
    suggests("suggest.wide", &wide);
    suggests("suggest.ima", &ima);
    suggests("suggest.ms", &ms);
    suggest("suggest.small", &mono, TAG_PCM, 0, 0, 0, 1, 16);
    suggest("suggest.tiny", &mono, TAG_PCM, 0, 0, 0, 1, 14);
    suggest("suggest.zero", &mono, TAG_PCM, 0, 0, 0, 1, 0);
    suggest("suggest.flag", &mono, TAG_PCM, 0, 0, 0, 0x10, 18);
    {
        FORMAT to;
        base_format(&to, TAG_PCM, 0, 0, 0, 0, 0, 0);
        SetLastError(MARK);
        answer("suggest.zero.baddriver", acmFormatSuggest((HACMDRIVER)0x1234, &mono, &to, 0, 0x00010000u));
        end();
    }

    for (i = 1; i <= 7; i++) {
        metric("metric.count", NULL, i);
    }
    for (i = 20; i <= 27; i++) {
        metric("metric.global", NULL, i);
    }
    metric("metric.filter", NULL, 50);
    metric("metric.format", NULL, 50);
    metric("metric.filtersize", NULL, 100);
    metric("metric.support", NULL, 100);
    metric("metric.priority", NULL, 101);
    metric("metric.unknown", NULL, 999);
    SetLastError(MARK);
    answer("metric.noout", acmMetrics(NULL, 1, NULL));
    end();

    open("open.same", &mono, &mono, 0, 0);
    open("open.query", &mono, &wide, 0, QUERY);
    open("open.query.no", &mono, &ima, 0, QUERY);
    open("open.async", &mono, &wide, 0, 2);
    open("open.nonrealtime", &mono, &wide, 0, NONREALTIME);
    open("open.flag", &mono, &wide, 0, 0x100);
    open("open.ima.encode", &mono, &ima, 0, NONREALTIME);
    open("open.ima.ms", &ima, &ms, 0, 0);
    copy_format(&odd, &mono);
    odd.words[6] = 3;
    open("open.align", &odd, &mono, 0, 0);
    copy_format(&odd, &mono);
    odd.words[4] = 1;
    open("open.average", &odd, &mono, 0, 0);
    open("open.average.to", &mono, &odd, 0, 0);
    copy_format(&odd, &mono);
    odd.words[7] = 24;
    odd.words[6] = 3;
    open("open.24", &odd, &mono, 0, 0);
    copy_format(&odd, &mono);
    odd.words[1] = 0;
    open("open.nochannel", &odd, &mono, 0, 0);
    copy_format(&odd, &mono);
    odd.words[2] = 0;
    open("open.norate", &odd, &mono, 0, 0);
    pcm_format(&odd, 4, 22050, 16);
    open("open.four", &odd, &mono, 0, 0);
    copy_format(&odd, &mono);
    odd.words[8] = 7;
    open("open.extra", &odd, &mono, 0, 0);
    copy_format(&odd, &mono);
    odd.words[0] = 0x7777;
    open("open.unknown", &odd, &mono, 0, 0);
    open("open.nullfrom", NULL, &mono, 0, 0);
    open("open.nullto", &mono, NULL, 0, 0);
    SetLastError(MARK);
    answer("open.noout", acmStreamOpen(NULL, NULL, &mono, &wide, NULL, 0, 0, 0));
    end();
    SetLastError(MARK);
    answer("open.noout.query", acmStreamOpen(NULL, NULL, &mono, &wide, NULL, 0, 0, QUERY));
    end();
    SetLastError(MARK);
    answer("open.baddriver", acmStreamOpen(&stream, (HACMDRIVER)0x1234, &mono, &wide, NULL, 0, 0, 0));
    end();

    SetLastError(MARK);
    answer("run.open", acmStreamOpen(&stream, NULL, &mono, &wide, NULL, 0, 0, 0));
    end();
    acmStreamOpen(&second, NULL, &mono, &wide, NULL, 0, 0, 0);
    size = 0x55555555;
    SetLastError(MARK);
    answer("size.flag", acmStreamSize(stream, 100, &size, 2));
    put_value(" size", size);
    end();
    SetLastError(MARK);
    answer("size.noout", acmStreamSize(stream, 100, NULL, 0));
    end();
    size = 0x55555555;
    SetLastError(MARK);
    answer("size.null", acmStreamSize(NULL, 100, &size, 0));
    put_value(" size", size);
    end();
    SetLastError(MARK);
    answer("size.huge", acmStreamSize(stream, 0xFFFFFFF0u, &size, 0));
    put_value(" size", size);
    end();

    zero(&header, sizeof header);
    header.size = sizeof header;
    header.source = source;
    header.source_length = 100;
    header.target = target;
    header.target_length = sizeof target;
    header.source_used = 0x11;
    header.target_used = 0x22;
    SetLastError(MARK);
    put_header("convert.unprepared", acmStreamConvert(stream, &header, 0), &header);
    SetLastError(MARK);
    put_header("unprepare.unprepared", acmStreamUnprepareHeader(stream, &header, 0), &header);
    SetLastError(MARK);
    put_header("prepare.flag", acmStreamPrepareHeader(stream, &header, 1), &header);
    header.size = 80;
    SetLastError(MARK);
    put_header("prepare.small", acmStreamPrepareHeader(stream, &header, 0), &header);
    header.size = sizeof header - 1;
    SetLastError(MARK);
    put_header("prepare.short", acmStreamPrepareHeader(stream, &header, 0), &header);
    header.size = sizeof header;
    header.source = NULL;
    SetLastError(MARK);
    put_header("prepare.nosource", acmStreamPrepareHeader(stream, &header, 0), &header);
    header.source = source;
    header.target = NULL;
    SetLastError(MARK);
    put_header("prepare.notarget", acmStreamPrepareHeader(stream, &header, 0), &header);
    header.target = target;
    header.source_length = 0;
    SetLastError(MARK);
    put_header("prepare.empty", acmStreamPrepareHeader(stream, &header, 0), &header);
    header.source_length = 1;
    SetLastError(MARK);
    put_header("prepare.one", acmStreamPrepareHeader(stream, &header, 0), &header);
    acmStreamUnprepareHeader(stream, &header, 0);
    header.source_length = 100;
    header.status = 0;
    SetLastError(MARK);
    put_header("prepare", acmStreamPrepareHeader(stream, &header, 0), &header);
    SetLastError(MARK);
    put_header("prepare.again", acmStreamPrepareHeader(stream, &header, 0), &header);
    SetLastError(MARK);
    put_header("convert.other", acmStreamConvert(second, &header, 0), &header);
    SetLastError(MARK);
    put_header("convert.flag", acmStreamConvert(stream, &header, 0x100), &header);
    SetLastError(MARK);
    put_header("convert", acmStreamConvert(stream, &header, 0), &header);
    put_words("words", target, 24);
    end();
    SetLastError(MARK);
    put_header("convert.again", acmStreamConvert(stream, &header, 0), &header);
    header.source_length = 60;
    SetLastError(MARK);
    put_header("convert.less", acmStreamConvert(stream, &header, 0), &header);
    header.source_length = 200;
    SetLastError(MARK);
    put_header("convert.longer", acmStreamConvert(stream, &header, 0), &header);
    header.source_length = 100;
    header.source = source + 2;
    SetLastError(MARK);
    put_header("convert.moved", acmStreamConvert(stream, &header, 0), &header);
    header.source = source;
    header.target_length = 0;
    SetLastError(MARK);
    put_header("convert.noroom", acmStreamConvert(stream, &header, 0), &header);
    header.target_length = sizeof target;
    header.source_length = 0;
    SetLastError(MARK);
    put_header("convert.empty", acmStreamConvert(stream, &header, 0), &header);
    header.source_length = 60;
    SetLastError(MARK);
    put_header("unprepare.less", acmStreamUnprepareHeader(stream, &header, 0), &header);
    header.source_length = 100;
    SetLastError(MARK);
    put_header("unprepare.other", acmStreamUnprepareHeader(second, &header, 0), &header);
    SetLastError(MARK);
    answer("reset", acmStreamReset(stream, 0));
    end();
    SetLastError(MARK);
    answer("reset.flag", acmStreamReset(stream, 1));
    end();
    SetLastError(MARK);
    answer("reset.null", acmStreamReset(NULL, 0));
    end();
    SetLastError(MARK);
    answer("close.prepared", acmStreamClose(second, 0));
    end();
    SetLastError(MARK);
    put_header("unprepare", acmStreamUnprepareHeader(stream, &header, 0), &header);
    SetLastError(MARK);
    answer("close.flag", acmStreamClose(stream, 1));
    end();
    SetLastError(MARK);
    answer("close", acmStreamClose(stream, 0));
    end();
    SetLastError(MARK);
    answer("close.null", acmStreamClose(NULL, 0));
    end();
    SetLastError(MARK);
    put_header("convert.null", acmStreamConvert(NULL, &header, 0), &header);
    SetLastError(MARK);
    answer("prepare.nullheader", acmStreamPrepareHeader(NULL, NULL, 0));
    end();
    put("acmstream: end\r\n");
    ExitProcess(42);
}
