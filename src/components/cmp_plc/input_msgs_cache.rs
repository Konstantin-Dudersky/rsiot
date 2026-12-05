use std::sync::Arc;

use tokio::sync::Mutex;

use crate::message::Message;

#[derive(Clone)]
pub struct InputMsgsCache<TMsg>(Arc<Mutex<Vec<Message<TMsg>>>>);

impl<TMsg> InputMsgsCache<TMsg> {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(vec![])))
    }

    pub async fn insert(&self, msg: Message<TMsg>) {
        self.0.lock().await.push(msg);
    }

    pub async fn get_all_and_clear(self) -> Vec<Message<TMsg>> {
        let v: Vec<Message<TMsg>> = {
            let mut lock = self.0.lock().await;
            std::mem::take(&mut lock)
        };

        v
    }
}
