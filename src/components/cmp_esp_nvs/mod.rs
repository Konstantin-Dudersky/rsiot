//! Компонент для сохранения / извлечения данных из сохраняемой области памяти (NVS - Non-Volatile
//! Storage)

mod component;
mod config;
mod error;
mod fn_process;
mod load_data_from_nvs;

pub use {component::Cmp, config::Config, error::Error, load_data_from_nvs::load_data_from_nvs};
