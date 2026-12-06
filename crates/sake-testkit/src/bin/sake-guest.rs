//! ゲストの実行ファイルと、ゲストが読むデータを `<ディレクトリ>` へ書き出す。
//! CI の Windows のジョブが、同じ実行ファイルを実機で動かすために使う。週次の fuzz は、
//! 関数を呼ぶ作った実行ファイル (`synth.exe`) と合わせて PE の対象の種にする。

use std::path::PathBuf;
use std::process::ExitCode;

use sake_testkit::synth;

/// 書き出すゲストの実行ファイルと DLL とデータ (作った `synth.exe` の他)。
const FILES: [(&str, &[u8]); 122] = [
    ("timecaps.exe", sake_testkit::TIMECAPS),
    ("coinit.exe", sake_testkit::COINIT),
    ("menu.exe", sake_testkit::MENU),
    ("headless.exe", sake_testkit::HEADLESS),
    ("window.exe", sake_testkit::WINDOW),
    ("gdi.exe", sake_testkit::GDI),
    ("audio.exe", sake_testkit::AUDIO),
    ("input.exe", sake_testkit::INPUT),
    ("gui.exe", sake_testkit::GUI),
    ("ddraw.exe", sake_testkit::DDRAW),
    ("compute.exe", sake_testkit::COMPUTE),
    ("tls.exe", sake_testkit::TLS),
    ("critsec.exe", sake_testkit::CRITSEC),
    ("dll.exe", sake_testkit::DLL),
    ("x87.exe", sake_testkit::X87),
    ("slots.exe", sake_testkit::SLOTS),
    ("process.exe", sake_testkit::PROCESS),
    ("environ.exe", sake_testkit::ENVIRON),
    ("seek.exe", sake_testkit::SEEK),
    ("stdio.exe", sake_testkit::STDIO),
    ("printf.exe", sake_testkit::PRINTF),
    ("threadexit.exe", sake_testkit::THREADEXIT),
    ("jump.exe", sake_testkit::JUMP),
    ("locale.exe", sake_testkit::LOCALE),
    ("locks.exe", sake_testkit::LOCKS),
    ("atof.exe", sake_testkit::ATOF),
    ("signal.exe", sake_testkit::SIGNAL),
    ("abort.exe", sake_testkit::ABORT),
    ("amsgexit.exe", sake_testkit::AMSGEXIT),
    ("modules.exe", sake_testkit::MODULES),
    ("mutex.exe", sake_testkit::MUTEX),
    ("clock.exe", sake_testkit::CLOCK),
    ("dynamic.exe", sake_testkit::DYNAMIC),
    ("mmtimer.exe", sake_testkit::MMTIMER),
    ("image.exe", sake_testkit::IMAGE),
    ("owndc.exe", sake_testkit::OWNDC),
    ("keyboard.exe", sake_testkit::KEYBOARD),
    ("acp.exe", sake_testkit::ACP),
    ("mbcs.exe", sake_testkit::MBCS),
    ("nls.exe", sake_testkit::NLS),
    ("version.exe", sake_testkit::VERSION),
    ("frame.exe", sake_testkit::FRAME),
    ("sdlwindow.exe", sake_testkit::SDLWINDOW),
    ("screen.exe", sake_testkit::SCREEN),
    ("cursor.exe", sake_testkit::CURSOR),
    ("joystick.exe", sake_testkit::JOYSTICK),
    ("heap.exe", sake_testkit::HEAP),
    ("semaphore.exe", sake_testkit::SEMAPHORE),
    ("track.exe", sake_testkit::TRACK),
    ("capture.exe", sake_testkit::CAPTURE),
    ("calendar.exe", sake_testkit::CALENDAR),
    ("tangent.exe", sake_testkit::TANGENT),
    ("folders.exe", sake_testkit::FOLDERS),
    ("sjispath.exe", sake_testkit::SJISPATH),
    ("wavetext.exe", sake_testkit::WAVETEXT),
    ("mfstack.exe", sake_testkit::MFSTACK),
    ("mfinvalid.exe", sake_testkit::MFINVALID),
    ("mfzero.exe", sake_testkit::MFZERO),
    ("mfdenormal.exe", sake_testkit::MFDENORMAL),
    ("mfoverflow.exe", sake_testkit::MFOVERFLOW),
    ("mfunderflow.exe", sake_testkit::MFUNDERFLOW),
    ("mfinexact.exe", sake_testkit::MFINEXACT),
    ("seh.exe", sake_testkit::SEH),
    ("sehunhandled.exe", sake_testkit::SEHUNHANDLED),
    ("sehsearch.exe", sake_testkit::SEHSEARCH),
    ("sehrefuse.exe", sake_testkit::SEHREFUSE),
    ("sehdisposition.exe", sake_testkit::SEHDISPOSITION),
    ("sehsafe.exe", sake_testkit::SEHSAFE),
    ("sehnoseh.exe", sake_testkit::SEHNOSEH),
    ("sehbottom.exe", sake_testkit::SEHBOTTOM),
    ("vmfail.exe", sake_testkit::VMFAIL),
    ("addr16.exe", sake_testkit::ADDR16),
    ("vquery.exe", sake_testkit::VQUERY),
    ("globalmem.exe", sake_testkit::GLOBALMEM),
    ("registry.exe", sake_testkit::REGISTRY),
    ("lstr.exe", sake_testkit::LSTR),
    ("lcdump.exe", sake_testkit::LCDUMP),
    ("loadex.exe", sake_testkit::LOADEX),
    ("imgwrite.exe", sake_testkit::IMGWRITE),
    ("loadstr.exe", sake_testkit::LOADSTR),
    ("metrics.exe", sake_testkit::METRICS),
    ("devcaps.exe", sake_testkit::DEVCAPS),
    ("metricfirst.exe", sake_testkit::METRICFIRST),
    ("heapcreate.exe", sake_testkit::HEAPCREATE),
    ("envw.exe", sake_testkit::ENVW),
    ("sehunwindro.exe", sake_testkit::SEHUNWINDRO),
    ("sehbadtarget.exe", sake_testkit::SEHBADTARGET),
    ("palette.exe", sake_testkit::PALETTE),
    ("ctype.exe", sake_testkit::CTYPE),
    ("compcheck.exe", sake_testkit::COMPCHECK),
    ("procid.exe", sake_testkit::PROCID),
    ("casemap.exe", sake_testkit::CASEMAP),
    ("namedmutex.exe", sake_testkit::NAMEDMUTEX),
    ("curdir.exe", sake_testkit::CURDIR),
    ("windir.exe", sake_testkit::WINDIR),
    ("accel.exe", sake_testkit::ACCEL),
    ("stock.exe", sake_testkit::STOCK),
    ("icons.exe", sake_testkit::ICONS),
    ("muldiv.exe", sake_testkit::MULDIV),
    ("atoms.exe", sake_testkit::ATOMS),
    ("spi.exe", sake_testkit::SPI),
    ("rescursor.exe", sake_testkit::RESCURSOR),
    ("monitors.exe", sake_testkit::MONITORS),
    ("fonts.exe", sake_testkit::FONTS),
    ("spikrkr.exe", sake_testkit::SPIKRKR),
    ("resicon.exe", sake_testkit::RESICON),
    ("oemchar.exe", sake_testkit::OEMCHAR),
    ("spifirst.exe", sake_testkit::SPIFIRST),
    ("sse.exe", sake_testkit::SSE),
    ("xmunhandled.exe", sake_testkit::XMUNHANDLED),
    ("crtstart.exe", sake_testkit::CRTSTART),
    ("crt.exe", sake_testkit::CRT),
    ("cp932.exe", sake_testkit::CP932),
    ("dllbase.dll", sake_testkit::DLLBASE),
    ("dllmod.dll", sake_testkit::DLLMOD),
    ("exit_during_read.exe", sake_testkit::EXIT_DURING_READ),
    ("data.txt", sake_testkit::HEADLESS_DATA),
    ("charlower.exe", sake_testkit::CHARLOWER),
    ("delphiapp.exe", sake_testkit::DELPHIAPP),
    ("suspended.exe", sake_testkit::SUSPENDED),
    ("affinity.exe", sake_testkit::AFFINITY),
    ("krkrboot.exe", sake_testkit::KRKRBOOT),
];

fn main() -> ExitCode {
    let Some(dir) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("使い方: sake-guest <ディレクトリ>");
        return ExitCode::from(2);
    };
    let synth = synth::program(
        &[
            synth::Call { function: "SetLastError", args: vec![synth::Arg::Value(7)] },
            synth::Call { function: "VirtualAlloc", args: [0, 0x1000, 0x3000, 4].map(synth::Arg::Value).to_vec() },
            synth::Call { function: "GetLastError", args: Vec::new() },
        ],
        b"C:\\data.txt\0",
    );
    let written = std::fs::create_dir_all(&dir)
        .and_then(|()| FILES.iter().try_for_each(|(name, bytes)| std::fs::write(dir.join(name), bytes)))
        .and_then(|()| std::fs::write(dir.join("synth.exe"), &synth));
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("sake-guest: {}: {error}", dir.display());
            ExitCode::FAILURE
        }
    }
}
