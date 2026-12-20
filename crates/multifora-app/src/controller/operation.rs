//! Подготовка запросов, выполнение операций и применение результатов.

mod execution;
mod preparation;
mod result;

use multifora_core::operations::OperationRequest;
use multifora_platform::worker::{OperationEvent, Worker};
use std::sync::{mpsc::Receiver, Arc};

pub(super) use preparation::EligibleRows;
pub use preparation::{ConfirmedOperation, PreparedOperation};

pub(super) struct ActiveOperation {
    worker: Worker<OperationEvent>,
    preparation_status: Receiver<String>,
    request: Option<Arc<OperationRequest>>,
    errors: Vec<String>,
}

impl ActiveOperation {
    pub(super) fn cancel(&self) {
        self.worker.cancellation.cancel();
    }
}
