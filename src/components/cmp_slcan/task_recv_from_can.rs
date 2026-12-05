use tokio::sync::mpsc;
use tokio_slcan::CanSocketRead;
use tracing::warn;

use crate::components_config::can_general::CanFrame;

use super::Error;

pub struct RecvFromCan {
    pub input: CanSocketRead,
    pub output: mpsc::Sender<CanFrame>,
}

impl RecvFromCan {
    pub async fn spawn(mut self) -> Result<(), Error> {
        while let frame = self.input.read().await {
            let frame = match frame {
                Ok(v) => v,
                Err(e) => {
                    warn!("{}", e);
                    continue;
                }
            };

            let frame = match frame {
                tokio_slcan::CanFrame::Can2(f) => f,
                tokio_slcan::CanFrame::CanFd(_) => {
                    warn!("CanFD frame, skipping");
                    continue;
                }
            };

            let id = frame.id().into();
            let data = frame.data().unwrap().to_vec();

            let frame = CanFrame::Normal { id, data };

            self.output
                .try_send(frame)
                .map_err(|_| Error::TokioSyncMpscSend)?;
        }

        Err(Error::TaskEndInput)
    }
}
