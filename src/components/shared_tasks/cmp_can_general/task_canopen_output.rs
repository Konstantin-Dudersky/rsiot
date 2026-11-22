use tokio::sync::mpsc;
use tracing::warn;

use crate::{
    components_config::can_general::CanFrame,
    executor::{MsgBusOutput, TrySendAndCheck},
    message::MsgDataBound,
};

pub struct CANopenOutput<TMsg, TError, TFnOutput>
where
    TMsg: MsgDataBound,
    TFnOutput: Fn(&canopen_std::MsgOut) -> anyhow::Result<Option<Vec<TMsg>>>,
{
    pub input: mpsc::Receiver<canopen_std::MsgOut>,
    pub output_msgbus: MsgBusOutput<TMsg>,
    pub output_canbus: mpsc::Sender<CanFrame>,
    pub fn_output: TFnOutput,
    pub error_task_end: fn() -> TError,
    pub error_tokio_mpsc_send: fn() -> TError,
}

impl<TMsg, TError, TFnOutput> CANopenOutput<TMsg, TError, TFnOutput>
where
    TMsg: MsgDataBound,
    TFnOutput: Fn(&canopen_std::MsgOut) -> anyhow::Result<Option<Vec<TMsg>>>,
{
    pub async fn spawn(mut self) -> Result<(), TError> {
        while let Some(msg_out) = self.input.recv().await {
            if let canopen_std::MsgOut::FrameToBus { cob_id, data } = &msg_out {
                let frame = CanFrame::Normal {
                    id: cob_id.into(),
                    data: data.clone(),
                };
                self.output_canbus
                    .try_send_and_check(frame, "CANopenOutput")
                    .map_err(|_| (self.error_tokio_mpsc_send)())?;
            }

            let msgs = (self.fn_output)(&msg_out);
            let msgs = match msgs {
                Ok(v) => v,
                Err(e) => {
                    warn!("Error in fn_output of CANopen Output task: {}", e);
                    continue;
                }
            };
            let Some(msgs) = msgs else {
                continue;
            };

            for msg in msgs {
                self.output_msgbus
                    .try_send_and_check(msg.to_message(), "CANopenOutput")
                    .map_err(|_| (self.error_tokio_mpsc_send)())?;
            }
        }

        Err((self.error_task_end)())
    }
}
