use serde::{Deserialize, Serialize};

use super::CanId;

/// CAN-кадр
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub enum CanFrame {
    /// Стандартный CAN-кадр в классическом CAN 2.0
    Normal {
        /// Идентификатор
        id: CanId,
        /// Данные
        data: Vec<u8>,
    },
    // Remote(CanRemoteFrame),
    /// CAN-кадр ошибки
    Error {
        /// Идентификатор
        id: CanId,
        /// Данные
        data: Vec<u8>,
    },
    // Fd(CanFdFrame),
}

impl CanFrame {
    /// Возвращает идентификатор кадра
    pub fn id(&self) -> CanId {
        match self {
            CanFrame::Normal { id, .. } => *id,
            CanFrame::Error { id, .. } => *id,
        }
    }

    /// Возвращает данные кадра
    pub fn data(&self) -> &[u8] {
        match self {
            CanFrame::Normal { data, .. } => data,
            CanFrame::Error { data, .. } => data,
        }
    }
}

impl embedded_can::Frame for CanFrame {
    fn new(id: impl Into<embedded_can::Id>, data: &[u8]) -> Option<Self> {
        let id: embedded_can::Id = id.into();
        let id: CanId = id.into();

        Some(Self::Normal {
            id,
            data: data.to_vec(),
        })
    }

    fn new_remote(id: impl Into<embedded_can::Id>, dlc: usize) -> Option<Self> {
        todo!()
    }

    fn is_extended(&self) -> bool {
        todo!()
    }

    fn is_remote_frame(&self) -> bool {
        todo!()
    }

    fn id(&self) -> embedded_can::Id {
        todo!()
    }

    fn dlc(&self) -> usize {
        todo!()
    }

    fn data(&self) -> &[u8] {
        todo!()
    }
}

// impl<TEmbedFrame> From<TEmbedFrame> for CanFrame
// where
//     TEmbedFrame: embedded_can::Frame,
// {
//     fn from(value: TEmbedFrame) -> Self {
//         let id: CanId = value.id().into();
//         if value.is_data_frame() {
//             Self::Normal {
//                 id,
//                 data: value.data().to_vec(),
//             }
//         } else {
//             todo!()
//         }
//     }
// }

// impl<TEmbedFrame> From<CanFrame> for TEmbedFrame
// where
//     TEmbedFrame: embedded_can::Frame,
// {
//     fn from(value: CanFrame) -> Self {}
// }
