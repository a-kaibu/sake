//! Windows の実行の区切りで、ゲストの外への通信を運ぶ。

use std::io;
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;

use rustls::ClientConfig;

use sake::end::{Broken, End};
use sake::run::Courier;
use sake::win::leaf::Bell;
use sake_windows::All;

use super::{Alias, Network, broken, tls};
use super::names::{Lookups, Resolve};

/// Windows の実行の外との接続の全て。
pub(crate) struct Outside<C> {
    network: Network<C, u64, u64, u64>,
    names: Lookups,
    /// TLS の信じる根の設定。初めて TLS でつなぐまで作らない。
    tls: Option<Arc<ClientConfig>>,
}

impl<C: Fn(SocketAddr) -> io::Result<TcpStream> + Clone + Send + 'static> Outside<C> {
    pub(crate) fn new(connect: C, resolve: Resolve) -> Outside<C> {
        Outside { network: Network::new(connect, Alias::default()), names: Lookups::new(resolve), tls: None }
    }
}

/// 運べなかったわけを、実行の終わり方にする。
const fn ended(stalled: sake_files::Stalled) -> End {
    match broken(stalled) {
        sake_files::Failure::Broken(what) => End::Broken(Broken::State(what)),
        sake_files::Failure::Refused(_) | sake_files::Failure::Unmeasured(_) | sake_files::Failure::Unnamed(_) => End::Broken(Broken::State("外の接続の口")),
    }
}

impl<C: Fn(SocketAddr) -> io::Result<TcpStream> + Clone + Send + 'static> Courier<All> for Outside<C> {
    fn carry(&mut self, leaves: &mut All) -> Result<Vec<Bell>, End> {
        let network = leaves.network();
        let wire = network.wire();
        let config = match &self.tls {
            Some(config) => config,
            None => self.tls.insert(tls::trusting(tls::operating_system_roots()).map_err(|_| End::Broken(Broken::State("TLS の設定を作れない")))?),
        };
        let secured = self.network.secure(wire, config).map_err(ended)?;
        let pumped = self.network.pump(wire).map_err(ended)?;
        let moved = self.names.pump(wire) || pumped || secured;
        Ok(if moved { network.bells() } else { Vec::new() })
    }

    fn awaiting(&mut self, leaves: &mut All) -> bool {
        sake_files::Outbound::networking(leaves.network().wire())
    }

    fn drain(&mut self, leaves: &mut All) -> Result<(), End> {
        let wire = leaves.network().wire();
        // (終わる直前に送った伝文は、接続が無くても運ぶ)
        self.network.pump(wire).map_err(ended)?;
        self.network.drain(wire).map_err(ended)
    }
}

#[cfg(test)]
mod tests;
