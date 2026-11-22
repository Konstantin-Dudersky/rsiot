use std::time::Duration;

use embedded_can::nb::Can;
use enumset::EnumSet;
use esp_idf_svc::{
    hal::can::{self, Alert, CanDriver},
    sys::{ESP_ERR_TIMEOUT, esp, twai_initiate_recovery},
};
use tokio::{
    sync::mpsc::{Receiver, Sender, error::TryRecvError},
    task::JoinSet,
    time::sleep,
};
use tracing::{debug, info, warn};

use crate::{
    components::{common_esp::duration_to_ticks, shared_tasks::cmp_can_general::CanGeneralTasks},
    components_config::can_general::CanFrame,
    executor::{Instant, MsgBusLinker},
    message::MsgDataBound,
};

use super::{Config, Error, can_filter::can_filter_convert};

pub async fn fn_process<TMsg, TFnInput>(
    config: Config<TMsg, TFnInput>,
    msgbus_linker: MsgBusLinker<TMsg>,
) -> super::Result<()>
where
    TMsg: 'static + MsgDataBound,
    TFnInput: 'static + Fn(&TMsg) -> anyhow::Result<Option<Vec<CanFrame>>> + Send + Sync,
{
    let mut task_set: JoinSet<Result<(), Error>> = JoinSet::new();

    // Общие задачи обмена по шине CAN
    let (mut ch_rx_send_to_can, ch_tx_recv_from_can) = CanGeneralTasks {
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

    // Фильтр
    let filter = can_filter_convert(&config.filters)?;

    // Скорость
    let timing = config.can_settings.bitrate.into();

    // Выбираем ошибки, которые драйвер будет выдавать при работе
    //
    // Из полного перечня исключены:
    // - Alert::AboveErrorWarning
    // - Alert::BelowErrorWarning
    // - Alert::PeripheralReset - создаётся очень много сообщений
    // - Alert::Success - возникает при успешной отправке - нет необходимости
    // - Alert::TransmitIdle - возникает после отправки - нет необходимости
    // - Alert::Received - возникает при успешном приёме
    //
    // Описание ошибок в документации:
    // https://docs.espressif.com/projects/esp-idf/en/v4.2/esp32/api-reference/peripherals/twai.html
    let mut alerts = EnumSet::new();
    alerts.insert(Alert::ActiveError); // Состояние ERROR ACTIVE
    alerts.insert(Alert::AlertAndLog);
    alerts.insert(Alert::ArbLost);
    alerts.insert(Alert::BusError);
    alerts.insert(Alert::BusOffline); // Состояние BUS OFF
    alerts.insert(Alert::BusRecovered);
    alerts.insert(Alert::ErrorPass); // Состояние ERROR PASSIVE
    alerts.insert(Alert::ReceiveFifoOverflow);
    alerts.insert(Alert::ReceiveQueueFull);
    alerts.insert(Alert::RecoveryInProgress);
    alerts.insert(Alert::TransmitFailed);
    alerts.insert(Alert::TransmitRetried);

    // Настройка драйвера CAN
    let can_driver_config = can::config::Config::new()
        .filter(filter)
        .timing(timing)
        .rx_queue_len(10)
        .tx_queue_len(10)
        .alerts(alerts);

    // Использовать асинхронный драйвер смысла нет. CanDriver не получится использовать из
    // нескольких задач.
    let mut can_driver =
        CanDriver::new(config.can, config.pin_tx, config.pin_rx, &can_driver_config)
            .map_err(Error::DriverCreate)?;

    // Запускаем драйвер
    can_driver_start(&mut can_driver)?;

    let mut state = DriverState::Run;

    loop {
        // Отправка кадров
        step_transmit(&mut can_driver, &mut ch_rx_send_to_can, &state)?;

        // Получение кадров
        step_receive(&mut can_driver, &ch_tx_recv_from_can)?;

        // Проверка ошибок
        step_read_alerts(&mut can_driver, &mut state)?;

        // Переключение для выполнения других задач
        sleep(Duration::from_millis(1)).await
    }
}

/// Шаг получения кадров
fn step_receive<'a>(
    can_driver: &mut CanDriver<'a>,
    ch_tx_recv_from_can: &Sender<CanFrame>,
) -> Result<(), Error> {
    // Проверяем наличие кадра в буфере

    loop {
        let frame = can_driver.receive();

        let frame = match frame {
            Ok(frame) => frame,

            Err(nb::Error::WouldBlock) => {
                // В буфере нет фреймов
                return Ok(());
            }
            Err(e) => {
                warn!("Error receiving CAN frame from recieve queue: {:?}", e);
                return Err(Error::ReceiveFrameFromBuffer(e));
            }
        };

        // Конвертируем данные
        let frame: CanFrame = frame.try_into()?;

        debug!("CAN frame received ({:?})", frame.id());

        // Отправка полученного кадра для дальнейшей обработки
        let res = ch_tx_recv_from_can.try_send(frame);
        if let Err(err) = res {
            warn!("Output channel full: {err}");
        }
    }
}

/// Шаг отправки кадров
fn step_transmit<'a>(
    can_driver: &mut CanDriver<'a>,
    ch_rx_send_to_can: &mut Receiver<CanFrame>,
    state: &DriverState,
) -> Result<(), Error> {
    loop {
        // Проверяем наличие кадров для отправки
        let frame = ch_rx_send_to_can.try_recv();
        let frame = match frame {
            Ok(val) => val,
            Err(err) => match err {
                TryRecvError::Empty => return Ok(()),
                TryRecvError::Disconnected => todo!(),
            },
        };

        debug!("CAN frame sended ({:?})", frame.id());

        // Конвертируем данные
        let frame_conv: Result<esp_idf_svc::hal::can::Frame, _> = frame.try_into();
        let frame = match frame_conv {
            Ok(v) => v,
            Err(e) => {
                warn!("Error converting CAN frame: {:?}", e);
                return Ok(());
            }
        };

        // Отправка кадра
        let res: Result<Option<can::Frame>, nb::Error<can::CanError>> = can_driver.transmit(&frame);
        if let Err(err) = res
            && matches!(state, DriverState::Run)
        {
            warn!("Error sending frame to CAN transmit queue: {:?}", err);
        }
    }
}

/// Шаг проверки сообщений и перезагрузка адаптера
fn step_read_alerts<'a>(
    can_driver: &mut CanDriver<'a>,
    state: &mut DriverState,
) -> Result<(), Error> {
    match state {
        DriverState::Run => (),
        DriverState::WaitRecovery(start_recovery) => {
            if start_recovery.elapsed() <= Duration::from_millis(2000) {
                return Ok(());
            } else {
                *state = DriverState::Run;
            }
        }
    }

    let timeout = duration_to_ticks(Duration::from_millis(0));
    let result = can_driver.read_alerts(timeout);
    match result {
        Ok(alerts) => {
            warn!("CAN alerts: {:?}", alerts);
            if alerts.contains(Alert::ErrorPass) || alerts.contains(Alert::BusError) {
                can_driver_recovery()?;
                *state = DriverState::WaitRecovery(Instant::now());
            }
            if alerts.contains(Alert::RecoveryInProgress) {
                can_driver_start(can_driver)?;
            }
        }
        Err(e) => {
            if e.code() != ESP_ERR_TIMEOUT {
                warn!("Error receiving CAN alerts: {:?}", e);
            }
        }
    };
    Ok(())
}

/// Запуск драйвера CAN
fn can_driver_start<'a>(can_driver: &mut CanDriver<'a>) -> Result<(), Error> {
    info!("CAN driver - start");
    let res = can_driver.start();
    if let Err(err) = res {
        warn!("Error starting CAN driver: {:?}", err);
        return Err(Error::DriverStart(err));
    }
    Ok(())
}

/// Восстановление драйвера CAN
///
/// Используется unsafe, поскольку в API CanDriver нет методов
fn can_driver_recovery() -> Result<(), Error> {
    info!("CAN driver - recovery");

    let res = esp!(unsafe { twai_initiate_recovery() });
    if let Err(err) = res {
        warn!("Error recovery CAN driver: {:?}", err);
        return Ok(());
    }
    Ok(())
}

enum DriverState {
    Run,
    WaitRecovery(Instant),
}
