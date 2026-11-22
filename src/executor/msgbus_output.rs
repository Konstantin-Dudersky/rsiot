use tokio::sync::mpsc;
use tracing::trace;
use uuid::Uuid;

use crate::message::{Message, MsgDataBound};

use super::{ComponentError, TrySendAndCheck, TrySendAndCheckError};

/// Шина MsgBus - отправка исходящих сообщений
pub struct MsgBusOutput<TMsg>
where
    TMsg: MsgDataBound,
{
    output: mpsc::Sender<Message<TMsg>>,
    id: Uuid,
}

impl<TMsg> MsgBusOutput<TMsg>
where
    TMsg: MsgDataBound,
{
    pub(crate) fn new(output: mpsc::Sender<Message<TMsg>>, id: Uuid) -> Self {
        Self { output, id }
    }

    /// Отправка исходящих сообщений
    pub async fn send(&self, mut msg: Message<TMsg>) -> Result<(), ComponentError> {
        trace!("Start send to output: {msg:?}");

        msg.set_cmp_source(&self.id);
        self.output
            .send(msg)
            .await
            .map_err(|e| ComponentError::CmpOutput(e.to_string()))
    }

    /// Попытка мгновенной отправки исходящих сообщений
    pub fn try_send(&self, mut msg: Message<TMsg>) -> Result<(), ComponentError> {
        trace!("Start send to output: {msg:?}");

        msg.set_cmp_source(&self.id);
        self.output
            .try_send(msg)
            .map_err(|e| ComponentError::CmpOutput(e.to_string()))
    }

    /// Отправка исходящих сообщений, в синхронном окружении
    pub fn send_blocking(&self, mut msg: Message<TMsg>) -> Result<(), ComponentError> {
        trace!("Start send to output: {msg:?}");

        msg.set_cmp_source(&self.id);

        self.output
            .blocking_send(msg)
            .map_err(|e| ComponentError::CmpOutput(e.to_string()))
    }

    /// Ёмкость канала
    pub fn max_capacity(&self) -> usize {
        self.output.max_capacity()
    }
}

impl<TMsg> Clone for MsgBusOutput<TMsg>
where
    TMsg: MsgDataBound,
{
    fn clone(&self) -> Self {
        Self {
            output: self.output.clone(),
            id: self.id,
        }
    }
}

impl<TMsg> TrySendAndCheck<Message<TMsg>> for MsgBusOutput<TMsg>
where
    TMsg: MsgDataBound,
{
    fn try_send_and_check(
        &self,
        mut msg: Message<TMsg>,
        task_name: &str,
    ) -> Result<(), TrySendAndCheckError> {
        msg.set_cmp_source(&self.id);
        self.output.try_send_and_check(msg, task_name)
    }
}
