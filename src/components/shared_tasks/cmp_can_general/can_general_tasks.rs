use canopen_std::CANopenNode;
use futures::TryFutureExt;
use tokio::{sync::mpsc, task::JoinSet};

use crate::{
    components_config::can_general::CanFrame,
    executor::{MsgBusLinker, join_set_spawn},
    message::MsgDataBound,
};

use super::{task_canopen_input, task_canopen_output, task_input::Input, task_output::Output};

pub(crate) struct CanGeneralTasks<'a, TMsg, TError, TFnInput>
where
    TMsg: MsgDataBound,
    TFnInput: Fn(&TMsg) -> anyhow::Result<Option<Vec<CanFrame>>>,
{
    /// Подключение к шине сообщений
    pub msgbus_linker: MsgBusLinker<TMsg>,

    /// Ссылка на коллекцию задач tokio
    pub task_set: &'a mut JoinSet<Result<(), TError>>,

    pub fn_input: TFnInput,

    pub fn_output: fn(CanFrame) -> anyhow::Result<Option<Vec<TMsg>>>,

    pub canopen_node: Option<ConfigCANopenNode<TMsg>>,

    pub error_task_end_input: fn() -> TError,

    pub error_task_end_output: fn() -> TError,

    pub error_tokio_mpsc_send: fn() -> TError,
    pub error_canopen: fn(canopen_std::Error) -> TError,
}

impl<TMsg, TError, TFnInput> CanGeneralTasks<'_, TMsg, TError, TFnInput>
where
    TMsg: 'static + MsgDataBound,
    TError: 'static + Send,
    TFnInput: 'static + Fn(&TMsg) -> anyhow::Result<Option<Vec<CanFrame>>> + Send,
{
    pub fn spawn(self) -> (mpsc::Receiver<CanFrame>, mpsc::Sender<CanFrame>) {
        let buffer_size = self.msgbus_linker.max_capacity();

        let (ch_tx_send_to_can, ch_rx_send_to_can) = mpsc::channel::<CanFrame>(buffer_size);
        let (ch_tx_recv_from_can, ch_rx_recv_from_can) = mpsc::channel::<CanFrame>(buffer_size);

        let (ch_tx_send_to_canopen, ch_rx_send_to_canopen) =
            mpsc::channel::<canopen_std::MsgIn>(buffer_size);

        let (ch_tx_recv_from_canopen, ch_rx_recv_from_canopen) =
            mpsc::channel::<canopen_std::MsgOut>(buffer_size);

        // Отправка кадров в CAN
        let task = Input {
            input: self.msgbus_linker.input(),
            output: ch_tx_send_to_can.clone(),
            fn_input: self.fn_input,
            error_task_end: self.error_task_end_input,
            error_tokio_mpsc_send: self.error_tokio_mpsc_send,
        };
        join_set_spawn(self.task_set, "can_general_tasks | input", task.spawn());

        // Получение кадров из CAN
        let task = Output {
            input: ch_rx_recv_from_can,
            output: self.msgbus_linker.output(),
            output_to_canopen: ch_tx_send_to_canopen.clone(),
            canopen_active: self.canopen_node.is_some(),
            fn_output: self.fn_output,
            error_task_end: self.error_task_end_output,
            error_tokio_mpsc_send: self.error_tokio_mpsc_send,
        };
        join_set_spawn(self.task_set, "can_general_tasks | output", task.spawn());

        if let Some(config) = self.canopen_node {
            let task = task_canopen_input::CANopenInput {
                input: self.msgbus_linker.input(),
                output: ch_tx_send_to_canopen,
                fn_input: config.fn_input,
                error_task_end: self.error_task_end_output,
                error_tokio_mpsc_send: self.error_tokio_mpsc_send,
            };
            join_set_spawn(
                self.task_set,
                "can_general_tasks | canopen_input",
                task.spawn(),
            );

            let task = task_canopen_output::CANopenOutput {
                input: ch_rx_recv_from_canopen,
                output_msgbus: self.msgbus_linker.output(),
                output_canbus: ch_tx_send_to_can,
                fn_output: config.fn_output,
                error_task_end: self.error_task_end_output,
                error_tokio_mpsc_send: self.error_tokio_mpsc_send,
            };
            join_set_spawn(
                self.task_set,
                "can_general_tasks | canopen_output",
                task.spawn(),
            );

            let task = CANopenNode {
                input: ch_rx_send_to_canopen,
                output: ch_tx_recv_from_canopen,
                node_id: config.node_id,
                eds_file: config.eds_file,
                objects: config.objects,
            };
            join_set_spawn(
                self.task_set,
                "can_general_tasks | canopen",
                task.run().map_err(self.error_canopen),
            );
        }

        drop(self.msgbus_linker);

        (ch_rx_send_to_can, ch_tx_recv_from_can)
    }
}

/// Настройка узла CANopen
#[derive(Clone)]
pub struct ConfigCANopenNode<TMsg>
where
    TMsg: MsgDataBound,
{
    /// Форирование запросов в CANopen на основе входящих сообщений
    pub fn_input: fn(&TMsg) -> anyhow::Result<Option<Vec<canopen_std::MsgIn>>>,

    /// Обработка ответов из CANopen и формирование исходящих сообщений
    pub fn_output: fn(&canopen_std::MsgOut) -> anyhow::Result<Option<Vec<TMsg>>>,

    /// Адрес узла CANopen
    pub node_id: u8,

    /// Содержимое EDS файла
    ///
    /// Включить с помощью `include_str!()`
    pub eds_file: &'static str,

    /// Дополнительные объекты. Имеют более высокий приоритет, чем определённые в EDS файле
    pub objects: Vec<canopen_std::types::Object>,
}
