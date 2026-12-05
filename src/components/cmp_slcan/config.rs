use tokio_slcan::{AutoRetransmissionMode, NominalBitRate, OperatingMode};

use crate::{
    components::shared_tasks::ConfigCANopenNode, components_config::can_general::CanFrame,
    message::MsgDataBound,
};

#[derive(Clone)]
pub struct Config<TMsg, TFnInput>
where
    TMsg: MsgDataBound,
    TFnInput: Fn(&TMsg) -> anyhow::Result<Option<Vec<CanFrame>>>,
{
    /// # Пример
    ///
    /// ```rust
    /// fn_input: |_| None
    /// ```
    pub fn_input: TFnInput,

    /// # Пример
    ///
    /// ```rust
    /// fn_output: |_| vec![]
    /// ```
    pub fn_output: fn(CanFrame) -> anyhow::Result<Option<Vec<TMsg>>>,

    pub path: String,
    pub bitrate: NominalBitRate,
    pub operating_mode: OperatingMode,
    pub auto_retrensmission_mode: AutoRetransmissionMode,

    /// Скорость последовательного порта. По умолчанию на большинстве адаптеров 115_200
    pub serial_baud_rate: u32,

    pub canopen_node: Option<ConfigCANopenNode<TMsg>>,
}
