//! WMI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の WbemCli.h の宣言の順で、guest/wmi.h と同じ (試験 com_vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::instruments;
use crate::porter::Porter;
use sake_ole32_core::wmi::calls::{ConnectServer, CreateInstanceEnum, Get, Next, Release, add_ref, query_interface};
use sake::win::api::api;
use sake::win::ole32::com::{Interface, Slot};

/// IWbemLocator。
pub static IWBEMLOCATOR: Interface = Interface {
    module: sake::win::api::Dll::Ole32,
    name: "IWbemLocator",
    slots: &[
        Slot::Api(api!(Ole32, "IWbemLocator::QueryInterface", narrow pure(instruments) query_interface)),
        Slot::Api(api!(Ole32, "IWbemLocator::AddRef", narrow pure(instruments) add_ref)),
        Slot::Api(api!(Ole32, "IWbemLocator::Release", narrow step(instruments, via Porter) Release)),
        Slot::Api(api!(Ole32, "IWbemLocator::ConnectServer", narrow step(instruments, via Porter) ConnectServer, loads WmiConnection)),
    ],
};

/// IWbemServices。
pub static IWBEMSERVICES: Interface = Interface {
    module: sake::win::api::Dll::Ole32,
    name: "IWbemServices",
    slots: &[
        Slot::Api(api!(Ole32, "IWbemServices::QueryInterface", narrow pure(instruments) query_interface)),
        Slot::Api(api!(Ole32, "IWbemServices::AddRef", narrow pure(instruments) add_ref)),
        Slot::Api(api!(Ole32, "IWbemServices::Release", narrow step(instruments, via Porter) Release)),
        Slot::Missing("IWbemServices::OpenNamespace"),
        Slot::Missing("IWbemServices::CancelAsyncCall"),
        Slot::Missing("IWbemServices::QueryObjectSink"),
        Slot::Missing("IWbemServices::GetObject"),
        Slot::Missing("IWbemServices::GetObjectAsync"),
        Slot::Missing("IWbemServices::PutClass"),
        Slot::Missing("IWbemServices::PutClassAsync"),
        Slot::Missing("IWbemServices::DeleteClass"),
        Slot::Missing("IWbemServices::DeleteClassAsync"),
        Slot::Missing("IWbemServices::CreateClassEnum"),
        Slot::Missing("IWbemServices::CreateClassEnumAsync"),
        Slot::Missing("IWbemServices::PutInstance"),
        Slot::Missing("IWbemServices::PutInstanceAsync"),
        Slot::Missing("IWbemServices::DeleteInstance"),
        Slot::Missing("IWbemServices::DeleteInstanceAsync"),
        Slot::Api(api!(Ole32, "IWbemServices::CreateInstanceEnum", narrow step(instruments, via Porter) CreateInstanceEnum)),
        Slot::Missing("IWbemServices::CreateInstanceEnumAsync"),
        Slot::Missing("IWbemServices::ExecQuery"),
        Slot::Missing("IWbemServices::ExecQueryAsync"),
        Slot::Missing("IWbemServices::ExecNotificationQuery"),
        Slot::Missing("IWbemServices::ExecNotificationQueryAsync"),
        Slot::Missing("IWbemServices::ExecMethod"),
        Slot::Missing("IWbemServices::ExecMethodAsync"),
    ],
};

/// IEnumWbemClassObject。
pub static IENUMWBEMCLASSOBJECT: Interface = Interface {
    module: sake::win::api::Dll::Ole32,
    name: "IEnumWbemClassObject",
    slots: &[
        Slot::Api(api!(Ole32, "IEnumWbemClassObject::QueryInterface", narrow pure(instruments) query_interface)),
        Slot::Api(api!(Ole32, "IEnumWbemClassObject::AddRef", narrow pure(instruments) add_ref)),
        Slot::Api(api!(Ole32, "IEnumWbemClassObject::Release", narrow step(instruments, via Porter) Release)),
        Slot::Missing("IEnumWbemClassObject::Reset"),
        Slot::Api(api!(Ole32, "IEnumWbemClassObject::Next", narrow step(instruments, via Porter) Next)),
        Slot::Missing("IEnumWbemClassObject::NextAsync"),
        Slot::Missing("IEnumWbemClassObject::Clone"),
        Slot::Missing("IEnumWbemClassObject::Skip"),
    ],
};

/// IWbemClassObject。
pub static IWBEMCLASSOBJECT: Interface = Interface {
    module: sake::win::api::Dll::Ole32,
    name: "IWbemClassObject",
    slots: &[
        Slot::Api(api!(Ole32, "IWbemClassObject::QueryInterface", narrow pure(instruments) query_interface)),
        Slot::Api(api!(Ole32, "IWbemClassObject::AddRef", narrow pure(instruments) add_ref)),
        Slot::Api(api!(Ole32, "IWbemClassObject::Release", narrow step(instruments, via Porter) Release)),
        Slot::Missing("IWbemClassObject::GetQualifierSet"),
        Slot::Api(api!(Ole32, "IWbemClassObject::Get", narrow step(instruments, via Porter) Get)),
        Slot::Missing("IWbemClassObject::Put"),
        Slot::Missing("IWbemClassObject::Delete"),
        Slot::Missing("IWbemClassObject::GetNames"),
        Slot::Missing("IWbemClassObject::BeginEnumeration"),
        Slot::Missing("IWbemClassObject::Next"),
        Slot::Missing("IWbemClassObject::EndEnumeration"),
        Slot::Missing("IWbemClassObject::GetPropertyQualifierSet"),
        Slot::Missing("IWbemClassObject::Clone"),
        Slot::Missing("IWbemClassObject::GetObjectText"),
        Slot::Missing("IWbemClassObject::SpawnDerivedClass"),
        Slot::Missing("IWbemClassObject::SpawnInstance"),
        Slot::Missing("IWbemClassObject::CompareTo"),
        Slot::Missing("IWbemClassObject::GetPropertyOrigin"),
        Slot::Missing("IWbemClassObject::InheritsFrom"),
        Slot::Missing("IWbemClassObject::GetMethod"),
        Slot::Missing("IWbemClassObject::PutMethod"),
        Slot::Missing("IWbemClassObject::DeleteMethod"),
        Slot::Missing("IWbemClassObject::BeginMethodEnumeration"),
        Slot::Missing("IWbemClassObject::NextMethod"),
        Slot::Missing("IWbemClassObject::EndMethodEnumeration"),
        Slot::Missing("IWbemClassObject::GetMethodQualifierSet"),
        Slot::Missing("IWbemClassObject::GetMethodOrigin"),
    ],
};

#[cfg(test)]
mod tests {
    use super::{IENUMWBEMCLASSOBJECT, IWBEMCLASSOBJECT, IWBEMLOCATOR, IWBEMSERVICES, Interface};

    /// WMI のインターフェイスの表は、SDK の宣言を写したゲストのヘッダの順と同じ。
    #[test]
    fn com_vtables() {
        let tables = [&IWBEMLOCATOR, &IWBEMSERVICES, &IENUMWBEMCLASSOBJECT, &IWBEMCLASSOBJECT].map(Interface::methods);
        sake_testkit::vtable::same_order(include_str!("../../../../guest/wmi.h"), &tables);
    }
}
