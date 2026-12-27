//! Bounded single-permit FIFO synthesis queue with RAII cancellation release.

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::{Instant, timeout_at};

/// Errors returned while waiting for a synthesis queue permit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueError {
    /// Active slot plus waiting queue have reached `max_queue_depth`.
    Full,
    /// Caller's deadline elapsed before acquiring the synthesis slot.
    Timeout,
}

impl fmt::Display for QueueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Full => write!(f, "synthesis queue is full"),
            Self::Timeout => write!(f, "timed out waiting in synthesis queue"),
        }
    }
}

impl std::error::Error for QueueError {}

/// Single-permit FIFO admission queue serializing upstream synthesis work.
#[derive(Clone)]
pub struct SynthesisQueue {
    semaphore: Arc<Semaphore>,
    in_system: Arc<AtomicUsize>,
    max_in_system: usize,
}

struct QueueSlotGuard {
    in_system: Arc<AtomicUsize>,
    transferred: bool,
}

impl Drop for QueueSlotGuard {
    fn drop(&mut self) {
        if !self.transferred {
            self.in_system.fetch_sub(1, Ordering::AcqRel);
        }
    }
}

/// RAII guard holding the active synthesis slot and queue capacity token.
pub struct SynthesisPermit {
    _permit: OwnedSemaphorePermit,
    in_system: Arc<AtomicUsize>,
}

impl Drop for SynthesisPermit {
    fn drop(&mut self) {
        self.in_system.fetch_sub(1, Ordering::AcqRel);
    }
}

impl SynthesisQueue {
    /// Creates a queue permitting 1 active job and up to `max_queue_depth` waiting jobs.
    pub fn new(max_queue_depth: usize) -> Self {
        Self {
            semaphore: Arc::new(Semaphore::new(1)),
            in_system: Arc::new(AtomicUsize::new(0)),
            max_in_system: max_queue_depth.saturating_add(1),
        }
    }

    fn try_reserve_slot(&self) -> Result<QueueSlotGuard, QueueError> {
        let mut current = self.in_system.load(Ordering::Acquire);
        loop {
            if current >= self.max_in_system {
                return Err(QueueError::Full);
            }
            match self.in_system.compare_exchange_weak(
                current,
                current + 1,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Ok(QueueSlotGuard {
                        in_system: Arc::clone(&self.in_system),
                        transferred: false,
                    });
                }
                Err(observed) => current = observed,
            }
        }
    }

    /// Acquires the single synthesis permit before `deadline`, returning `Full` if bounded capacity is exhausted.
    pub async fn acquire_until(&self, deadline: Instant) -> Result<SynthesisPermit, QueueError> {
        if Instant::now() >= deadline {
            return Err(QueueError::Timeout);
        }
        let mut slot = self.try_reserve_slot()?;
        let permit = timeout_at(deadline, Arc::clone(&self.semaphore).acquire_owned())
            .await
            .map_err(|_| QueueError::Timeout)?
            .map_err(|_| QueueError::Timeout)?;
        // `timeout_at` polls the inner future before checking the timer; re-check after acquisition.
        if Instant::now() >= deadline {
            drop(permit);
            return Err(QueueError::Timeout);
        }
        slot.transferred = true;
        Ok(SynthesisPermit {
            _permit: permit,
            in_system: Arc::clone(&self.in_system),
        })
    }
}
