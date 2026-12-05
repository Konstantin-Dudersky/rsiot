use tokio::sync::mpsc;
use tokio_slcan::CanSocketWrite;

use crate::components_config::can_general::CanFrame;

use super::Error;

pub struct SendToCan {
    pub input: mpsc::Receiver<CanFrame>,
    pub output: CanSocketWrite,
}
impl SendToCan {
    pub async fn spawn(mut self) -> Result<(), Error> {
        while let Some(frame) = self.input.recv().await {
            tracing::trace!("Sending frame: {frame:?}");

            let id: embedded_can::Id = frame.id().try_into().unwrap();
            let data = frame.data();

            let frame = tokio_slcan::Can2Frame::new_data(id, data).unwrap();
            let frame: tokio_slcan::CanFrame = frame.into();

            self.output.write(frame).await.unwrap();
        }
        Err(Error::TaskEndOutput)
    }
}
