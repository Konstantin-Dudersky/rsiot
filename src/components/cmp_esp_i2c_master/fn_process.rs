use std::time::Duration;

use esp_idf_svc::hal::{
    delay::TickType,
    i2c::{self, I2c, I2cDriver, Operation as EspOperation},
    units::FromValueType,
};
use tokio::{sync::mpsc, task::JoinSet, time::sleep};
use tracing::trace;

use crate::{
    components::shared_tasks::fieldbus_execution::FieldbusExecution,
    components_config::{
        i2c_master::{self, I2cAddress, Operation},
        master_device::{FieldbusRequestWithIndex, FieldbusResponseWithIndex},
    },
    executor::{MsgBusLinker, join_set_spawn},
    message::MsgDataBound,
};

use super::{Config, ConfigBaudrate, Error};

pub async fn fn_process<TMsg, TI2c>(
    config: Config<TMsg, TI2c>,
    msgbus_linker: MsgBusLinker<TMsg>,
) -> super::Result<()>
where
    TMsg: MsgDataBound + 'static,
    TI2c: I2c + 'static,
{
    // Настраиваем I2C
    let baudrate = match config.baudrate {
        ConfigBaudrate::Standard => 100_u32.kHz(),
        ConfigBaudrate::Fast => 400_u32.kHz(),
    };
    let i2c_config = i2c::config::Config::new()
        .baudrate(baudrate.into())
        .sda_enable_pullup(config.pullup_enable)
        .scl_enable_pullup(config.pullup_enable);
    let i2c = I2cDriver::new(config.i2c, config.sda, config.scl, &i2c_config)
        .map_err(Error::I2cDriverCreation)?;

    let mut task_set: JoinSet<Result<(), Error>> = JoinSet::new();

    let config_fn_process_master = FieldbusExecution {
        msgbus_linker,
        task_set: &mut task_set,
        error_filter: Error::TaskFilter,
        error_mpsc_to_msgbus: Error::TaskMpscToMsgBus,
        error_master_device: Error::DeviceError,
        error_tokiompscsend: || Error::TokioSyncMpsc,
        devices: config.devices,
        fn_diag: config.fn_diag,
        fn_diag_period: config.fn_diag_period,
    };
    let (ch_rx_devices_to_fieldbus, ch_tx_fieldbus_to_devices, _ch_tx_device_to_diag) =
        config_fn_process_master.spawn();

    let task = I2cComm {
        input: ch_rx_devices_to_fieldbus,
        output: ch_tx_fieldbus_to_devices,
        i2c_driver: i2c,
        timeout: config.timeout,
    };
    join_set_spawn(&mut task_set, "cmp_esp_i2c_master | i2c_comm", task.spawn());

    while let Some(res) = task_set.join_next().await {
        res??
    }

    Err(Error::FnProcessEnd)
}

pub struct I2cComm {
    pub input: mpsc::Receiver<FieldbusRequestWithIndex<i2c_master::FieldbusRequest>>,
    pub output: mpsc::Sender<FieldbusResponseWithIndex<i2c_master::FieldbusResponse>>,
    pub i2c_driver: I2cDriver<'static>,
    pub timeout: Duration,
}

impl I2cComm {
    pub async fn spawn(mut self) -> super::Result<()> {
        while let Some(fieldbus_request) = self.input.recv().await {
            trace!("New i2c request: {:?}", fieldbus_request);

            let device_index = fieldbus_request.device_index;
            let request = fieldbus_request.request;

            // Выполняем все операции в цикле
            let response_payload = {
                // Ответы от слейва
                let mut responses = vec![];
                let mut error = "".to_string();

                for operation in request.operations {
                    let response = make_i2c_operation(
                        &mut self.i2c_driver,
                        request.address,
                        &operation,
                        self.timeout,
                    )
                    .await;
                    let response = match response {
                        Ok(response) => response,
                        Err(err) => {
                            // warn!("Error during I2C operation: {:?}", err);
                            error = err.to_string();
                            break;
                        }
                    };
                    if let Some(response) = response {
                        responses.push(response);
                    }
                }

                if error.is_empty() {
                    Ok(responses)
                } else {
                    Err(error)
                }
            };

            let response = i2c_master::FieldbusResponse {
                request_creation_time: request.request_creation_time,
                request_duration: request.request_creation_time.elapsed(),
                request_kind: request.request_kind,
                payload: response_payload,
            };
            let response_with_index = FieldbusResponseWithIndex {
                device_index,
                response,
            };
            self.output
                .send(response_with_index)
                .await
                .map_err(|_| Error::TokioSyncMpsc)?;
        }

        Err(Error::TaskEndI2cComm)
    }
}

/// Выполняем обмен данными
///
/// Если присутствует операция чтения, то возвращаем данные
async fn make_i2c_operation<'a>(
    i2c_driver: &mut I2cDriver<'a>,
    i2c_address: I2cAddress,
    operation: &Operation,
    timeout: Duration,
) -> Result<Option<Vec<u8>>, Error> {
    // Определяем адрес
    let address = match i2c_address {
        I2cAddress::Direct { address } => address,
        I2cAddress::Mux {
            mux_address,
            channel,
            address,
        } => {
            // Открываем канал на мультиплексоре
            let mux_data = [2_u8.pow(channel as u32)];
            let mut transaction = [EspOperation::Write(&mux_data)];
            i2c_driver
                .transaction(mux_address, &mut transaction, millis_to_ticks(timeout))
                .map_err(|error_code| Error::I2cTransaction {
                    description: "Multiplexor open channel".into(),
                    error_code,
                })?;

            address
        }
    };

    let read_result = match operation {
        Operation::Delay { delay } => {
            sleep(*delay).await;
            Ok(Some(vec![]))
        }
        Operation::WriteRead {
            write_data,
            read_size,
        } => {
            let mut read_data = vec![0; *read_size];
            let mut transaction = [
                EspOperation::Write(write_data),
                EspOperation::Read(&mut read_data),
            ];

            i2c_driver
                .transaction(address, &mut transaction, millis_to_ticks(timeout))
                .map_err(|error_code| Error::I2cTransaction {
                    description: "Write and read to device".into(),
                    error_code,
                })?;

            trace!("Read data: {:x?}", read_data);
            Ok(Some(read_data))
        }
        Operation::Write { write_data } => {
            let mut transaction = [EspOperation::Write(write_data)];
            i2c_driver
                .transaction(address, &mut transaction, millis_to_ticks(timeout))
                .map_err(|error_code| Error::I2cTransaction {
                    description: "Write to device".into(),
                    error_code,
                })?;
            Ok(Some(vec![]))
        }
        Operation::Read { read_size } => {
            let mut read_data = vec![0; *read_size];
            let mut transaction = [EspOperation::Read(&mut read_data)];
            i2c_driver
                .transaction(address, &mut transaction, millis_to_ticks(timeout))
                .map_err(|error_code| Error::I2cTransaction {
                    description: "Read from device".into(),
                    error_code,
                })?;
            trace!("Read data: {:x?}", read_data);
            Ok(Some(read_data))
        }
    };

    // Закрываем все каналы на мультиплексоре
    match i2c_address {
        I2cAddress::Direct { .. } => (),
        I2cAddress::Mux { mux_address, .. } => {
            let mut transaction = [EspOperation::Write(&[0x00])];
            i2c_driver
                .transaction(mux_address, &mut transaction, millis_to_ticks(timeout))
                .map_err(|error_code| Error::I2cTransaction {
                    description: "Multiplexor close channel".into(),
                    error_code,
                })?;
        }
    };

    read_result
}

fn millis_to_ticks(millis: Duration) -> u32 {
    let millis = millis.as_millis() as u64;
    let tick = TickType::new_millis(millis);
    tick.ticks()
}
