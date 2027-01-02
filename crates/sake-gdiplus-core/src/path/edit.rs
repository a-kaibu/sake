//! `GdipGetPathLastPoint`、`GdipReversePath`、`GdipAddPathPath`。

use sake_gdiplus_rules::status::Status;
use sake_winapi::args::{EnumNumber, GpPath};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::calls::State;
use crate::cases::GdiplusCase;
use crate::objects::{answer, held, held_mut};

/// `GdipGetPathLastPoint(道, REAL の点の出力先)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: 道か出力先が NULL か点が無ければ InvalidParameter、他は最後の点を書いて Ok @test(sake::guests gdippthr::the_default_host_matches_windows)
pub fn get_path_last_point(mut state: State<'_>, (path, out): (GpPath, Va)) -> Result<Answer, Halt> {
    if out.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let point = match held(state.paths, path.0)? {
        Ok(path) => path.last_point(),
        Err(status) => return Ok(answer(status)),
    };
    let Some(point) = point else { return Ok(answer(Status::InvalidParameter)) };
    state.guest.write(out, [point.x.bits().to_le_bytes(), point.y.bits().to_le_bytes()].as_flattened())?;
    Ok(answer(Status::Ok))
}

/// `GdipReversePath(道)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`、閉じる印のほかの印のある点は `UnmeasuredMarkedPath`
/// - 後: 道が NULL なら InvalidParameter、他は点の順を逆にして Ok @test(sake::guests gdippthr::the_default_host_matches_windows)
pub fn reverse_path(state: State<'_>, (path,): (GpPath,)) -> Result<Answer, Halt> {
    match held_mut(state.paths, path.0)? {
        Ok(path) => {
            *path = path.reversed().ok_or_else(|| Halt::Refused(GdiplusCase::UnmeasuredMarkedPath.into()))?;
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}

/// `GdipAddPathPath(道, 足す道, つなぐか)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: どちらかが NULL か足す道に点が無ければ InvalidParameter、他は足して Ok @test(sake::guests gdippthr::the_default_host_matches_windows)
pub fn add_path_path(state: State<'_>, (path, added, connect): (GpPath, GpPath, EnumNumber)) -> Result<Answer, Halt> {
    if path.0 == 0 || added.0 == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let added = match held(state.paths, added.0)? {
        Ok(added) => added.clone(),
        Err(status) => return Ok(answer(status)),
    };
    if added.nodes.is_empty() {
        return Ok(answer(Status::InvalidParameter));
    }
    match held_mut(state.paths, path.0)? {
        Ok(path) => {
            path.append(&added, connect.0 != 0);
            Ok(answer(Status::Ok))
        }
        Err(status) => Ok(answer(status)),
    }
}
