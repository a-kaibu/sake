//! Windows に初めから入っているサービスの名前。CI の Windows の `EnumServicesStatus` の名前 (guest/services.c で測った。後から
//! 入れた製品と任意の機能を除く) と、クライアントの Windows だけの `wscsvc`・Xbox のもの。

/// 小文字にした名前。
const NAMES: [&str; 223] = [
    "alg", "appidsvc", "appinfo", "appmgmt", "appreadiness", "appvclient", "appxsvc", "audioendpointbuilder",
    "audiosrv", "axinstsv", "bdesvc", "bfe", "bits", "bluetoothuserservice", "brokerinfrastructure", "btagservice",
    "bthavctpsvc", "bthserv", "camsvc", "captureservice", "cbdhsvc", "cdpsvc", "certpropsvc", "clipsvc",
    "cloudbackuprestoresvc", "comsysapp", "consentuxusersvc", "coremessagingregistrar",
    "credentialenrollmentmanagerusersvc", "cryptsvc", "cscservice", "dcomlaunch", "dcsvc", "defragsvc",
    "deviceassociationbrokersvc", "deviceassociationservice", "deviceinstall", "devicepickerusersvc",
    "devicesflowusersvc", "devquerybroker", "dhcp", "diagtrack", "dispbrokerdesktopsvc", "displayenhancementservice",
    "dmenrollmentsvc", "dmwappushservice", "dnscache", "dosvc", "dot3svc", "dps", "dsmsvc", "dssvc", "eaphost", "efs",
    "embeddedmode", "entappsvc", "eventlog", "eventsystem", "fdphost", "fdrespub", "fontcache", "fontcache3.0.0.0",
    "frameserver", "frameservermonitor", "gameinputsvc", "gpsvc", "graphicsperfsvc", "hidserv", "hns", "hvhost",
    "ikeext", "installservice", "inventorysvc", "iphlpsvc", "keyiso", "ktmrm", "lanmanserver", "lanmanworkstation",
    "lfsvc", "licensemanager", "lltdsvc", "lmhosts", "localkdc", "lsm", "lxpsvc", "mapsbroker", "mcpmanagementservice",
    "mdcoresvc", "mpssvc", "msdtc", "msiscsi", "msiserver", "naturalauthentication", "ncasvc", "ncbservice", "netlogon",
    "netman", "netprofm", "netsetupsvc", "nettcpportsharing", "ngcctnrsvc", "ngcsvc", "nlasvc", "npsmsvc", "nsi",
    "p9rdrservice", "pcasvc", "perfhost", "pla", "plugplay", "policyagent", "power", "printdeviceconfigurationservice",
    "printnotify", "printscanbrokerservice", "printworkflowusersvc", "profsvc", "pushtoinstall", "qwave", "rasauto",
    "rasman", "remoteaccess", "remoteregistry", "rmsvc", "rpceptmapper", "rpclocator", "rpcss", "samss", "scardsvr",
    "scdeviceenum", "schedule", "scpolicysvc", "seclogon", "securityhealthservice", "semgrsvc", "sens", "sense",
    "sensordataservice", "sensorservice", "sensrsvc", "sessionenv", "sharedaccess", "shellhwdetection", "smphost",
    "snmptrap", "spooler", "sppsvc", "ssdpsrv", "ssh-agent", "sstpsvc", "staterepository", "stisvc", "storsvc", "svsvc",
    "swprv", "sysmain", "systemeventsbroker", "tapisrv", "termservice", "textinputmanagementservice", "themes",
    "tieringengineservice", "timebrokersvc", "tokenbroker", "trkwks", "trustedinstaller", "tzautoupdate", "udkusersvc",
    "uevagentservice", "umrdpservice", "upnphost", "usermanager", "usosvc", "vaultsvc", "vds", "vmicguestinterface",
    "vmicheartbeat", "vmickvpexchange", "vmicrdv", "vmicshutdown", "vmictimesync", "vmicvmsession", "vmicvss", "vss",
    "w32time", "waasmedicsvc", "walletservice", "warpjitsvc", "wbiosrvc", "wcmsvc", "wcncsvc", "wdiservicehost",
    "wdisystemhost", "wdnissvc", "wecsvc", "wephostsvc", "wercplsupport", "wersvc", "wfdsconmgrsvc", "wiarpc",
    "windefend", "winhttpautoproxysvc", "winmgmt", "winrm", "wisvc", "wlansvc", "wlidsvc", "wmansvc", "wmiapsrv",
    "wmpnetworksvc", "workfolderssvc", "wpdbusenum", "wpnservice", "wpnuserservice", "wsaifabricsvc", "wscsvc",
    "wsearch", "wuauserv", "xblauthmanager", "xblgamesave", "xboxgipsvc", "xboxnetapisvc", "zthelper",
];

/// `name` が大文字と小文字を区別せず一覧にあるか。
///
/// # 契約
/// - 後: 一覧の名前は大文字でも真 @test(prop_builtin_names_are_found_in_any_case)
#[must_use]
pub(super) fn contains(name: &[u8]) -> bool {
    NAMES.iter().any(|known| known.as_bytes().eq_ignore_ascii_case(name))
}

#[cfg(test)]
mod tests;
