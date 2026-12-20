//! Отменяемое фоновое сканирование очереди и выполнение операций.
//! Владелец фоновой задачи получает сообщения в потоке интерфейса.

mod operation;
mod scan;

use std::{
    io,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::Receiver,
        Arc,
    },
    thread::{self, JoinHandle},
};

pub use operation::{
    issue, run_rename, run_rename_undo, run_rename_undo_with_recovery, run_rename_verified,
    run_rename_with_recovery, start_operation, start_rename, OperationEvent,
};
pub use scan::{start_scan, ScanEvent, ScanReport, ScanRequest};

#[derive(Debug, Clone, Default)]
pub struct Cancellation(Arc<AtomicBool>);

impl Cancellation {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    pub fn checkpoint(&self) -> io::Result<()> {
        if self.is_cancelled() {
            Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "Операция отменена пользователем",
            ))
        } else {
            Ok(())
        }
    }
}

pub struct Worker<E> {
    pub events: Receiver<E>,
    pub cancellation: Cancellation,
    thread: Option<JoinHandle<()>>,
}

impl<E> Worker<E> {
    pub fn is_finished(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub fn join(mut self) -> thread::Result<()> {
        self.cancellation.cancel();
        // У потребителя больше нет доступа к событиям, поэтому освобождаем отправителя.
        drop(std::mem::replace(
            &mut self.events,
            std::sync::mpsc::channel().1,
        ));
        self.thread.take().expect("worker thread").join()
    }
}

impl<E> Drop for Worker<E> {
    fn drop(&mut self) {
        self.cancellation.cancel();
    }
}
