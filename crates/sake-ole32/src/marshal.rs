//! インターフェイスの受け渡しの表の行。処理と測った決まりは [`sake_ole32_core::marshal::calls`]。

use sake::win::api::{Api, api};
use sake::win::ole32::registry::registry;
use sake_ole32_core::marshal::calls::{
    CoGetInterfaceAndReleaseStream, CoMarshalInterThreadInterfaceInStream, CoMarshalInterface, CoReleaseMarshalData, CoUnmarshalInterface,
};

use crate::porter::Porter;

/// 受け渡しの関数。
pub static APIS: [Api; 5] = [
    api!(Ole32, "CoMarshalInterface", narrow step(registry, via Porter) CoMarshalInterface),
    api!(Ole32, "CoUnmarshalInterface", narrow step(registry, via Porter) CoUnmarshalInterface),
    api!(Ole32, "CoReleaseMarshalData", narrow step(registry, via Porter) CoReleaseMarshalData),
    api!(Ole32, "CoMarshalInterThreadInterfaceInStream", narrow step(registry, via Porter) CoMarshalInterThreadInterfaceInStream),
    api!(Ole32, "CoGetInterfaceAndReleaseStream", narrow step(registry, via Porter) CoGetInterfaceAndReleaseStream),
];
