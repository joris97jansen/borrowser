//! One job or unconsumed result per manager, enforced by the manager's lease.
use super::{
    DecodeResult, Lease,
    decoder::{Declaration, DecodeInput, ImageDecoder, RasterDecoder},
};
use app_api::RepaintHandle;
use std::sync::{Arc, mpsc};

pub(super) struct Job {
    pub lease: Lease,
    pub bytes: Arc<Vec<u8>>,
    pub declared: Declaration,
    pub repaint: Option<RepaintHandle>,
    #[cfg(test)]
    pub gate: Option<super::DecodeGate>,
}

pub(super) struct Worker {
    #[cfg(feature = "conformance-observation")]
    pub(super) handle: Option<std::thread::JoinHandle<()>>,
    jobs: mpsc::SyncSender<Job>,
    pub results: mpsc::Receiver<DecodeResult>,
}

// Armed only between accepting a job and publishing its result. On early
// exit the receiver must already be able to observe disconnection when
// the UI responds, even if the callback itself waits for that frame.
struct RecoveryWake(Option<RepaintHandle>);

impl Drop for RecoveryWake {
    fn drop(&mut self) {
        if let Some(wake) = self.0.take() {
            wake.request_now();
        }
    }
}

impl Worker {
    pub fn start() -> std::io::Result<Self> {
        let (jobs, queue) = mpsc::sync_channel::<Job>(1);
        let (done, results) = mpsc::sync_channel(1);
        // Dropping the manager disconnects both ends. Never join from a frame.
        let handle = std::thread::Builder::new()
            .name("image decoder".into())
            .spawn(move || {
                // Locals drop in reverse order: job (including its input),
                // sole result sender, then the recovery notification.
                let mut recovery = RecoveryWake(None);
                let publish = done;
                while let Ok(job) = queue.recv() {
                    recovery.0 = job.repaint;
                    let outcome = RasterDecoder.decode(DecodeInput {
                        bytes: &job.bytes,
                        declared: job.declared,
                    });
                    drop(job.bytes);
                    #[cfg(test)]
                    if let Some(gate) = job.gate
                        && !gate.wait()
                    {
                        break;
                    }
                    if publish
                        .send(DecodeResult {
                            lease: job.lease,
                            outcome,
                        })
                        .is_err()
                    {
                        // The manager and its result receiver are gone.
                        recovery.0 = None;
                        break;
                    }
                    if let Some(wake) = recovery.0.take() {
                        wake.request_now();
                    }
                }
            })?;
        #[cfg(not(feature = "conformance-observation"))]
        drop(handle);
        Ok(Self {
            jobs,
            results,
            #[cfg(feature = "conformance-observation")]
            handle: Some(handle),
        })
    }

    pub fn submit(&self, job: Job) -> bool {
        self.jobs.try_send(job).is_ok()
    }
}

#[cfg(test)]
impl Worker {
    pub fn shutdown_for_test(self) {
        drop(self.jobs);
        assert!(matches!(
            self.results.recv_timeout(std::time::Duration::from_secs(5)),
            Err(mpsc::RecvTimeoutError::Disconnected)
        ));
    }
}
