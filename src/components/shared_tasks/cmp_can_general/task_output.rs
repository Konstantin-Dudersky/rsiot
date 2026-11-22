use tokio::sync::mpsc;
use tracing::warn;

use crate::{
    components_config::can_general::CanFrame,
    executor::{MsgBusOutput, TrySendAndCheck},
    message::{Message, MsgDataBound},
};

pub struct Output<TMsg, TError>
where
    TMsg: MsgDataBound,
{
    pub input: mpsc::Receiver<CanFrame>,
    pub output: MsgBusOutput<TMsg>,
    pub output_to_canopen: mpsc::Sender<canopen_std::MsgIn>,
    pub canopen_active: bool,
    pub fn_output: fn(CanFrame) -> anyhow::Result<Option<Vec<TMsg>>>,
    pub error_task_end: fn() -> TError,
    pub error_tokio_mpsc_send: fn() -> TError,
}

impl<TMsg, TError> Output<TMsg, TError>
where
    TMsg: MsgDataBound,
{
    pub async fn spawn(mut self) -> Result<(), TError> {
        while let Some(frame) = self.input.recv().await {
            if self.canopen_active {
                let msg_in = canopen_std::MsgIn::FrameFromBus {
                    cob_id: frame.id().try_into().unwrap(),
                    data: frame.data().to_vec(),
                };
                self.output_to_canopen
                    .try_send_and_check(msg_in, "Output")
                    .map_err(|_| (self.error_tokio_mpsc_send)())?;
            }

            let msgs = (self.fn_output)(frame);
            let msgs = match msgs {
                Ok(v) => v,
                Err(e) => {
                    warn!("Error in fn_output of CAN Output task: {}", e);
                    continue;
                }
            };
            let Some(msgs) = msgs else { continue };

            for msg in msgs {
                let msg = Message::new_custom(msg);
                self.output
                    .try_send_and_check(msg, "Output")
                    .map_err(|_| (self.error_tokio_mpsc_send)())?;
            }
        }

        Err((self.error_task_end)())
    }
}
