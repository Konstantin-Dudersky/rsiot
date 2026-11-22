use tokio::sync::mpsc;
use tracing::warn;

use crate::{
    executor::{MsgBusInput, TrySendAndCheck},
    message::MsgDataBound,
};

pub struct CANopenInput<TMsg, TError, TFnInput>
where
    TMsg: MsgDataBound,
    TFnInput: Fn(&TMsg) -> anyhow::Result<Option<Vec<canopen_std::MsgIn>>>,
{
    pub input: MsgBusInput<TMsg>,
    pub output: mpsc::Sender<canopen_std::MsgIn>,
    pub fn_input: TFnInput,
    pub error_task_end: fn() -> TError,
    pub error_tokio_mpsc_send: fn() -> TError,
}

impl<TMsg, TError, TFnInput> CANopenInput<TMsg, TError, TFnInput>
where
    TMsg: MsgDataBound,
    TFnInput: Fn(&TMsg) -> anyhow::Result<Option<Vec<canopen_std::MsgIn>>>,
{
    pub async fn spawn(mut self) -> Result<(), TError> {
        while let Ok(msg) = self.input.recv().await {
            let Some(msg) = msg.get_custom_data() else {
                continue;
            };

            let msgs_in = (self.fn_input)(&msg);
            let msgs_in = match msgs_in {
                Ok(v) => v,
                Err(e) => {
                    warn!("Error in fn_input of CANopen Input task: {}", e);
                    continue;
                }
            };
            let Some(msgs_in) = msgs_in else {
                continue;
            };

            for msg_in in msgs_in {
                self.output
                    .try_send_and_check(msg_in, "CANopenInput")
                    .map_err(|_| (self.error_tokio_mpsc_send)())?;
            }
        }

        Err((self.error_task_end)())
    }
}
