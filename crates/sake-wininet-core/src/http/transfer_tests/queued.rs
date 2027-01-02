//! 非同期の仕事の性質: 裏のスレッドが知らせと完了を呼び、閉じると取り消す。

use sake_winapi::encoding::Encoding;
use proptest::prelude::*;
use sake_winapi::args::Number;
use sake_winapi::guest::Va;
use sake_winapi::invoke::Argument;
use sake_winapi::step::{Answer, Operation, Step};

use super::World;
use crate::http::send::{NetAsk, Request, ToldCloseHandle, ToldSendRequestA, Turn, turn};
use crate::http::status::Status;
use crate::http::{Entry, Hinternet, Node};

/// 手続きの番地。
const CALLBACK: u32 = 0x0040_1000;

impl World {
    /// 非同期のセッションと、その接続の要求。呼び出し側の値と知らせの手続きを持つ。
    fn queued_request(&mut self) -> Option<u32> {
        let (session, connection) = self.open()?;
        if let Some(Entry { node: Node::Internet { asynchronous, .. }, .. }) = self.handles.get_mut(session) {
            *asynchronous = true;
        }
        let request = self.request(connection)?;
        self.handles.set_callback(request, Status { target: CALLBACK, text: Encoding::Ansi })?;
        self.handles.get_mut(request).map(|entry: &mut Entry| entry.context = 1)?;
        Some(request)
    }

    /// 裏のスレッドを進め、呼んだ知らせの番号と中身を返す。相手が黙っていれば仕事を残して戻る。
    fn work(&mut self) -> Option<Vec<(u32, Vec<u8>)>> {
        let mut told = Vec::new();
        for _ in 0..1000 {
            match turn(&mut self.state().lend()).ok()? {
                Turn::Call(invoke) => {
                    let Some(&Argument::Value(code)) = invoke.args.get(2) else { return None };
                    let block = match invoke.args.get(3) {
                        Some(Argument::Block(block)) => block.clone(),
                        _ => Vec::new(),
                    };
                    told.push((code, block));
                }
                Turn::Ring => {}
                Turn::Sleep(_) if self.reply.is_empty() => break,
                Turn::Sleep(_) => self.serve(),
            }
        }
        Some(told)
    }
}

/// 頼みを出さなくなるまで関数を進め、答えを返す。
fn answer<O>(world: &mut World, args: O::Args) -> Option<Answer>
where
    O: for<'a> Operation<State<'a> = crate::http::send::Sending<'a>, Ask = Request>,
{
    let mut step = O::start(world.state().lend(), args).ok()?;
    for _ in 0..100 {
        match step {
            Step::Done(answer) => return Some(answer),
            Step::Ask(Request::Net(NetAsk::Ring | NetAsk::Wake) | Request::Tell(_), next) => step = O::resume(world.state().lend(), next, ()).ok()?,
            Step::Ask(Request::Net(NetAsk::Wait(_)), _) => return None,
        }
    }
    None
}

proptest! {
    /// 送る関数は ERROR_IO_PENDING を返し、知らせと完了は裏のスレッドが呼ぶ。受け取りの区切りによらない。
    #[test]
    fn a_queued_read_completes_with_its_notices(pieces in prop::collection::vec(1..20usize, 0..8)) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let request = world.queued_request().ok_or_else(|| TestCaseError::fail("request"))?;
        world.reply = b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".to_vec();
        world.pieces = pieces;
        let args = (Hinternet(request), Va::new(0), Number(0), Va::new(0), Number(0));
        let pending = answer::<ToldSendRequestA>(&mut world, args).ok_or_else(|| TestCaseError::fail("送れない"))?;
        prop_assert_eq!(pending.value, 0);
        prop_assert_eq!(pending.error.map(sake_winapi::error::WinError::number), Some(997));
        let told = world.work().ok_or_else(|| TestCaseError::fail("裏のスレッド"))?;
        prop_assert_eq!(told.first().map(|(code, _)| *code), Some(80));
        prop_assert_eq!(told.last(), Some(&(100, vec![1, 0, 0, 0, 0, 0, 0, 0])));
        // 仕事を終えた裏のスレッドは期限なく眠る
        prop_assert!(matches!(turn(&mut world.state().lend()), Ok(Turn::Sleep(None))));
    }

    /// 待っている操作のあるハンドルを閉じると、接続を閉じ、ERROR_INTERNET_OPERATION_CANCELLED で終えてから、ハンドルを閉じたことを知らせる。
    #[test]
    fn closing_cancels_the_queued_send(() in Just(())) {
        let mut world = World::new().ok_or_else(|| TestCaseError::fail("world"))?;
        let request = world.queued_request().ok_or_else(|| TestCaseError::fail("request"))?;
        let args = (Hinternet(request), Va::new(0), Number(0), Va::new(0), Number(0));
        answer::<ToldSendRequestA>(&mut world, args).ok_or_else(|| TestCaseError::fail("送れない"))?;
        world.work().ok_or_else(|| TestCaseError::fail("裏のスレッド"))?;
        let closed = answer::<ToldCloseHandle>(&mut world, (Hinternet(request),)).ok_or_else(|| TestCaseError::fail("閉じない"))?;
        prop_assert_eq!(closed.value, 1);
        let told = world.work().ok_or_else(|| TestCaseError::fail("裏のスレッド"))?;
        let codes: Vec<u32> = told.iter().map(|(code, _)| *code).collect();
        prop_assert_eq!(codes, [50, 51, 100, 70]);
        prop_assert_eq!(told.get(2).and_then(|(_, block)| block.get(4..8)), Some(&12017u32.to_le_bytes()[..]));
    }
}
