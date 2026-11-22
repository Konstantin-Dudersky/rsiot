use tokio::sync::mpsc::{self, error::TrySendError};
use tracing::warn;

#[allow(missing_docs)]
#[derive(Debug, thiserror::Error)]
pub enum TrySendAndCheckError {
    #[error("Send channel is closed")]
    Closed,

    #[error("Send channel is full")]
    Full,
}

/// Отправка в выходной канал и проверка результата
pub trait TrySendAndCheck<TMsg> {
    /// Проверить емкость канала и выдать предупреждение, если канал заполнен
    ///
    /// Возвращает true, если емкость меньше заданного уровня
    fn try_send_and_check(
        &self,
        message: TMsg,
        task_name: &str,
    ) -> Result<(), TrySendAndCheckError>;
}

impl<TMsg> TrySendAndCheck<TMsg> for mpsc::Sender<TMsg> {
    fn try_send_and_check(
        &self,
        message: TMsg,
        task_name: &str,
    ) -> Result<(), TrySendAndCheckError> {
        let result = self.try_send(message);
        match result {
            Ok(_) => Ok(()),
            Err(TrySendError::Closed(_)) => {
                warn!("Send channel in task {} is closed", task_name);
                Err(TrySendAndCheckError::Closed)
            }
            Err(TrySendError::Full(_)) => {
                warn!("Send channel in task {} is full", task_name);
                Err(TrySendAndCheckError::Full)
            }
        }
    }
}
