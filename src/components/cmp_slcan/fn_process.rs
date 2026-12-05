use tokio::task::JoinSet;

use crate::{
    components::shared_tasks::cmp_can_general::CanGeneralTasks,
    components_config::can_general::CanFrame,
    executor::{MsgBusLinker, join_set_spawn},
    message::MsgDataBound,
};

use super::{Config, Error, task_recv_from_can::RecvFromCan, task_send_to_can::SendToCan};

pub async fn fn_process<TMsg, TFnInput>(
    config: Config<TMsg, TFnInput>,
    msgbus_linker: MsgBusLinker<TMsg>,
) -> super::Result<()>
where
    TMsg: MsgDataBound + 'static,
    TFnInput: Fn(&TMsg) -> anyhow::Result<Option<Vec<CanFrame>>> + 'static + Send,
{
    let mut task_set: JoinSet<Result<(), Error>> = JoinSet::new();

    // Общие задачи обмена по шине CAN
    let (ch_rx_send_to_can, ch_tx_recv_from_can) = CanGeneralTasks {
        msgbus_linker,
        task_set: &mut task_set,
        fn_input: config.fn_input,
        fn_output: config.fn_output,
        canopen_node: config.canopen_node,
        error_task_end_input: || Error::TaskEndInput,
        error_task_end_output: || Error::TaskEndOutput,
        error_tokio_mpsc_send: || Error::TokioSyncMpscSend,
        error_canopen: |e| Error::CANopenError(e),
    }
    .spawn();

    let slcan_config = tokio_slcan::Config {
        path: config.path,
        bitrate: config.bitrate,
        operating_mode: config.operating_mode,
        auto_retrensmission_mode: config.auto_retrensmission_mode,
        serial_baud_rate: config.serial_baud_rate,
    };
    let (read, write) = tokio_slcan::setup_can_socket(slcan_config).await.unwrap();

    let task = RecvFromCan {
        input: read,
        output: ch_tx_recv_from_can,
    };
    join_set_spawn(&mut task_set, "TaskInput", task.spawn());

    let task = SendToCan {
        input: ch_rx_send_to_can,
        output: write,
    };
    join_set_spawn(&mut task_set, "TaskOutput", task.spawn());

    while let Some(res) = task_set.join_next().await {
        res??;
    }

    Err(Error::TaskEnd)
}
