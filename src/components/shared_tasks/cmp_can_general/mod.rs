//! Запуск общих задач компонентов cmp_linux_can и cmp_esp_can

mod can_general_tasks;
mod task_canopen_input;
mod task_canopen_output;
mod task_input;
mod task_output;

pub(crate) use can_general_tasks::CanGeneralTasks;
pub use can_general_tasks::ConfigCANopenNode;
