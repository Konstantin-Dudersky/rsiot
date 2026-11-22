use std::fmt::Debug;

use serde::{Serialize, de::DeserializeOwned};

use super::Error;

/// Загрузить данные из NVS
pub fn load_data_from_nvs<TStorageData>(namespace: impl AsRef<str>) -> Result<TStorageData, Error>
where
    TStorageData: Debug + Default + DeserializeOwned + Serialize,
{
    let mut storage = super::fn_process::create_storage(namespace)?;

    super::fn_process::load_data(&mut storage)
}
