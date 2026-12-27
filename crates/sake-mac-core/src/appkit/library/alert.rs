//! `NSAlert` のメソッドの表。

use super::{AlertMethod, Assembly, Method, Methods, methods};

/// `assembly` にメソッドの呼び口を置いて、名前と番地の表を返す。
pub(super) fn table(assembly: &mut Assembly) -> Methods {
    let mut ask = |method: AlertMethod| assembly.ask(Method::Alert(method));
    let mut table = methods([
        (b"setMessageText:", ask(AlertMethod::SetMessage)),
        (b"messageText", ask(AlertMethod::Message)),
        (b"setInformativeText:", ask(AlertMethod::SetInformative)),
        (b"informativeText", ask(AlertMethod::Informative)),
        (b"setAlertStyle:", ask(AlertMethod::SetStyle)),
        (b"alertStyle", ask(AlertMethod::Style)),
        (b"addButtonWithTitle:", ask(AlertMethod::AddButton)),
    ]);
    table.extend(methods([(b"beginSheetModalForWindow:completionHandler:", assembly.send_with_fourth(Method::Alert(AlertMethod::Begin)))]));
    table
}
