//! WMI のインターフェイスの仮想関数の表。
//!
//! 並びは SDK の WbemCli.h の宣言の順で、guest/wmi.h と同じ (sake-lint の com-vtables が確かめる)。
//! 実装していない方法は、呼ばれたら実装していない import として止まる。

use super::{add_ref, connect_server, create_instance_enum, get, next, query_interface, release};
use crate::win::api::{Api, api};
use crate::win::ole32::com::{Interface, Slot};

/// IWbemLocator。
pub static IWBEMLOCATOR: Interface = Interface {
    module: crate::win::api::Dll::Ole32,
    name: "IWbemLocator",
    slots: &[
        Slot::Api(api!(Ole32, "IWbemLocator::QueryInterface", typed query_interface)),
        Slot::Api(api!(Ole32, "IWbemLocator::AddRef", typed add_ref)),
        Slot::Api(api!(Ole32, "IWbemLocator::Release", typed release)),
        Slot::Api(api!(Ole32, "IWbemLocator::ConnectServer", typed connect_server, loads WmiConnection)),
    ],
};

/// IWbemServices。
pub static IWBEMSERVICES: Interface = Interface {
    module: crate::win::api::Dll::Ole32,
    name: "IWbemServices",
    slots: &[
        Slot::Api(api!(Ole32, "IWbemServices::QueryInterface", typed query_interface)),
        Slot::Api(api!(Ole32, "IWbemServices::AddRef", typed add_ref)),
        Slot::Api(api!(Ole32, "IWbemServices::Release", typed release)),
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
        Slot::Api(api!(Ole32, "IWbemServices::CreateInstanceEnum", typed create_instance_enum)),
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
    module: crate::win::api::Dll::Ole32,
    name: "IEnumWbemClassObject",
    slots: &[
        Slot::Api(api!(Ole32, "IEnumWbemClassObject::QueryInterface", typed query_interface)),
        Slot::Api(api!(Ole32, "IEnumWbemClassObject::AddRef", typed add_ref)),
        Slot::Api(api!(Ole32, "IEnumWbemClassObject::Release", typed release)),
        Slot::Missing("IEnumWbemClassObject::Reset"),
        Slot::Api(api!(Ole32, "IEnumWbemClassObject::Next", typed next)),
        Slot::Missing("IEnumWbemClassObject::NextAsync"),
        Slot::Missing("IEnumWbemClassObject::Clone"),
        Slot::Missing("IEnumWbemClassObject::Skip"),
    ],
};

/// IWbemClassObject。
pub static IWBEMCLASSOBJECT: Interface = Interface {
    module: crate::win::api::Dll::Ole32,
    name: "IWbemClassObject",
    slots: &[
        Slot::Api(api!(Ole32, "IWbemClassObject::QueryInterface", typed query_interface)),
        Slot::Api(api!(Ole32, "IWbemClassObject::AddRef", typed add_ref)),
        Slot::Api(api!(Ole32, "IWbemClassObject::Release", typed release)),
        Slot::Missing("IWbemClassObject::GetQualifierSet"),
        Slot::Api(api!(Ole32, "IWbemClassObject::Get", typed get)),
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
