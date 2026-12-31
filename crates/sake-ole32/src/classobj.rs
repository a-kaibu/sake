//! 登録したクラスのオブジェクトの関数の表の行。処理と測った決まりは [`sake_ole32_core::classobj::calls`]。

use sake::win::api::{Api, api};
use sake::win::ole32::registry::registry;
use sake_ole32_core::classobj::calls::{CoGetClassObject, CoRegisterClassObject, CoRevokeClassObject, class_objects_gate};

use crate::needs::unit;

/// クラスのオブジェクトの関数。
pub static APIS: [Api; 5] = [
    api!(Ole32, "CoRegisterClassObject", step(registry) CoRegisterClassObject),
    api!(Ole32, "CoRevokeClassObject", step(registry) CoRevokeClassObject),
    api!(Ole32, "CoSuspendClassObjects", pure(unit) class_objects_gate),
    api!(Ole32, "CoResumeClassObjects", pure(unit) class_objects_gate),
    api!(Ole32, "CoGetClassObject", step(registry) CoGetClassObject),
];
