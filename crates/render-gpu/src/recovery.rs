//! When to reconnect after the GPU device is lost, and with which backend (pure, tested).
//!
//! A lost device is reconnected at once with the same backend choice. Losses that keep coming
//! ([`LOSSES_BEFORE_FALLBACK`] within [`LOSS_WINDOW_MS`]) switch to WebGL2 — for a canvas that has
//! never held a WebGPU context; one that has cannot change its context type, so the policy then
//! keeps retrying WebGPU with a growing delay. The drawing never depends on the GPU: the engine
//! keeps working while the canvas waits.

use crate::gpu::BackendChoice;

/// Losses within the window that make the policy give up on the current backend.
pub const LOSSES_BEFORE_FALLBACK: usize = 3;
/// The window losses are counted in.
pub const LOSS_WINDOW_MS: f64 = 60_000.0;
/// The longest wait between reconnection attempts.
pub const MAX_RETRY_DELAY_MS: f64 = 8_000.0;

#[derive(Clone, Debug, Default)]
pub struct Recovery {
    /// When each recent loss happened (ms).
    losses: Vec<f64>,
    choice: BackendChoice,
    /// The canvas holds a WebGPU context (it can no longer give a WebGL2 one).
    webgpu_bound: bool,
    failures: u32,
    next_attempt: f64,
}

/// What to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan {
    /// Connect now with this choice.
    Connect(BackendChoice),
    /// Not yet (a retry delay is running).
    Wait,
}

impl Recovery {
    pub fn new(choice: BackendChoice) -> Recovery {
        Recovery { choice, ..Recovery::default() }
    }

    pub fn choice(&self) -> BackendChoice {
        self.choice
    }

    /// A connection succeeded on `backend` (`"webgpu"` or `"webgl2"`).
    pub fn connected(&mut self, backend: &str) {
        self.failures = 0;
        if backend == "webgpu" {
            self.webgpu_bound = true;
        }
    }

    /// The device was lost at `now`.
    pub fn lost(&mut self, now: f64) {
        self.losses.retain(|t| now - *t <= LOSS_WINDOW_MS);
        self.losses.push(now);
        if self.losses.len() >= LOSSES_BEFORE_FALLBACK && self.choice == BackendChoice::Auto && !self.webgpu_bound {
            log::warn!("GPU: {} device losses in a minute, switching to WebGL2", self.losses.len());
            self.choice = BackendChoice::WebGl;
            self.losses.clear();
        }
        self.next_attempt = now + self.delay();
    }

    /// A connection attempt failed at `now`.
    pub fn failed(&mut self, now: f64) {
        self.failures = self.failures.saturating_add(1);
        self.next_attempt = now + self.delay();
    }

    fn delay(&self) -> f64 {
        let n = self.failures.saturating_add(u32::try_from(self.losses.len().saturating_sub(1)).unwrap_or(u32::MAX));
        if n == 0 { 0.0 } else { (250.0 * 2f64.powi(i32::try_from(n.min(16)).unwrap_or(16))).min(MAX_RETRY_DELAY_MS) }
    }

    /// Whether to connect at `now`.
    pub fn plan(&self, now: f64) -> Plan {
        if now >= self.next_attempt { Plan::Connect(self.choice) } else { Plan::Wait }
    }
}
