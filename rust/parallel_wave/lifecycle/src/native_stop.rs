//! Native stop-epoch adapter wrapping [`FixtureQueue`] with caller-supplied
//! `(run_id, request_id, contact_epoch)` validation.

use crate::{ContactState, FixtureQueue, QueueState};

fn validate_non_empty(value: &str, err: StopError) -> Result<(), StopError> {
    if value.trim().is_empty() {
        Err(err)
    } else {
        Ok(())
    }
}

/// Errors produced by [`StopAck::new`] and [`NativeStopAdapter`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopError {
    EmptyRunId,
    EmptyRequestId,
    EmptyContactEpoch,
    InvalidTransition,
    NotPendingStop,
    ContactLost,
    StaleOrMismatchedAck,
    AlreadyConfirmed,
    UnchangedEpochOnReconnect,
}

/// Token issued when a stop request is accepted for a live `(run_id, request_id, contact_epoch)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopRequestToken {
    pub run_id: String,
    pub request_id: String,
    pub contact_epoch: String,
}

/// Acknowledgment payload carrying `(run_id, request_id, contact_epoch)` evidence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopAck {
    pub run_id: String,
    pub request_id: String,
    pub contact_epoch: String,
}

impl StopAck {
    /// Creates a new [`StopAck`], rejecting empty or whitespace-only fields.
    pub fn new(
        run_id: impl Into<String>,
        request_id: impl Into<String>,
        contact_epoch: impl Into<String>,
    ) -> Result<Self, StopError> {
        let run_id = run_id.into();
        let request_id = request_id.into();
        let contact_epoch = contact_epoch.into();
        validate_non_empty(&run_id, StopError::EmptyRunId)?;
        validate_non_empty(&request_id, StopError::EmptyRequestId)?;
        validate_non_empty(&contact_epoch, StopError::EmptyContactEpoch)?;
        Ok(Self {
            run_id,
            request_id,
            contact_epoch,
        })
    }

    fn validate(&self) -> Result<(), StopError> {
        validate_non_empty(&self.run_id, StopError::EmptyRunId)?;
        validate_non_empty(&self.request_id, StopError::EmptyRequestId)?;
        validate_non_empty(&self.contact_epoch, StopError::EmptyContactEpoch)?;
        Ok(())
    }
}

/// Point-in-time snapshot of [`NativeStopAdapter`] and its inner [`FixtureQueue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopSnapshot {
    pub status: QueueState,
    pub contact: ContactState,
    pub run_id: String,
    pub request_id: Option<String>,
    pub contact_epoch: String,
    pub dispatches: Vec<String>,
    pub current_in_flight: Option<u64>,
    pub last_reported_in_flight: Option<u64>,
    pub completed: Option<bool>,
}

/// Outcome of calling [`NativeStopAdapter::acknowledge`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AckOutcome {
    Confirmed(StopSnapshot),
    Ignored {
        reason: StopError,
        snapshot: StopSnapshot,
    },
}

/// Adapter enforcing exact `(run_id, request_id, contact_epoch)` matching over [`FixtureQueue`].
#[derive(Debug, Clone)]
pub struct NativeStopAdapter {
    queue: FixtureQueue,
    run_id: String,
    request_id: Option<String>,
    contact_epoch: String,
}

impl NativeStopAdapter {
    /// Creates a new adapter with a two-step [`FixtureQueue`] and validated initial epochs.
    pub fn new(
        run_id: impl Into<String>,
        initial_contact_epoch: impl Into<String>,
    ) -> Result<Self, StopError> {
        let run_id = run_id.into();
        let contact_epoch = initial_contact_epoch.into();
        validate_non_empty(&run_id, StopError::EmptyRunId)?;
        validate_non_empty(&contact_epoch, StopError::EmptyContactEpoch)?;
        Ok(Self {
            queue: FixtureQueue::two_step_fixture(),
            run_id,
            request_id: None,
            contact_epoch,
        })
    }

    /// Wraps an existing [`FixtureQueue`], binding directly to its `run_id`, `request_id`, and `contact_epoch`.
    pub fn from_queue(queue: FixtureQueue) -> Self {
        let run_id = queue.run_id().to_owned();
        let request_id = queue.request_id().map(str::to_owned);
        let contact_epoch = queue.contact_epoch().to_owned();
        Self {
            queue,
            run_id,
            request_id,
            contact_epoch,
        }
    }

    /// Dispatches the next pending item via [`FixtureQueue::poll`].
    pub fn dispatch_next(&mut self) -> Option<String> {
        self.queue.poll()
    }

    /// Records in-flight activity via [`FixtureQueue::activity_report`].
    pub fn record_activity(&mut self, count: u64) -> bool {
        self.queue.activity_report(count)
    }

    /// Transitions the queue to `StopRequested`, binding `request_id` to the live epoch.
    pub fn request_stop(&mut self, request_id: impl Into<String>) -> Result<StopRequestToken, StopError> {
        let request_id = request_id.into();
        validate_non_empty(&request_id, StopError::EmptyRequestId)?;
        if !self.queue.stop() {
            return Err(StopError::InvalidTransition);
        }
        self.request_id = Some(request_id.clone());
        Ok(StopRequestToken {
            run_id: self.run_id.clone(),
            request_id,
            contact_epoch: self.contact_epoch.clone(),
        })
    }

    /// Marks transport contact as lost via [`FixtureQueue::lose_contact`].
    pub fn lose_contact(&mut self) {
        self.queue.lose_contact();
    }

    /// Restores contact and rotates `contact_epoch` when transitioning from `ContactState::Lost`.
    pub fn reconnect(&mut self, new_contact_epoch: impl Into<String>) -> Result<String, StopError> {
        let new_contact_epoch = new_contact_epoch.into();
        validate_non_empty(&new_contact_epoch, StopError::EmptyContactEpoch)?;
        if self.queue.contact() == ContactState::Lost {
            if new_contact_epoch == self.contact_epoch {
                return Err(StopError::UnchangedEpochOnReconnect);
            }
            self.queue.reconnect();
            self.contact_epoch = new_contact_epoch;
        }
        Ok(self.contact_epoch.clone())
    }

    /// Returns the active [`StopRequestToken`] only while connected and pending stop confirmation.
    pub fn active_request_token(&self) -> Option<StopRequestToken> {
        if self.queue.state() == QueueState::StopRequested
            && self.queue.contact() == ContactState::Connected
        {
            self.request_id.as_ref().map(|request_id| StopRequestToken {
                run_id: self.run_id.clone(),
                request_id: request_id.clone(),
                contact_epoch: self.contact_epoch.clone(),
            })
        } else {
            None
        }
    }

    /// Validates `ack` against the live state and `(run_id, request_id, contact_epoch)`.
    pub fn acknowledge(&mut self, ack: &StopAck) -> AckOutcome {
        if let Err(reason) = ack.validate() {
            return AckOutcome::Ignored {
                reason,
                snapshot: self.snapshot(),
            };
        }
        if self.queue.state() == QueueState::StopConfirmed {
            return AckOutcome::Ignored {
                reason: StopError::AlreadyConfirmed,
                snapshot: self.snapshot(),
            };
        }
        if self.queue.state() != QueueState::StopRequested {
            return AckOutcome::Ignored {
                reason: StopError::NotPendingStop,
                snapshot: self.snapshot(),
            };
        }
        if self.queue.contact() != ContactState::Connected {
            return AckOutcome::Ignored {
                reason: StopError::ContactLost,
                snapshot: self.snapshot(),
            };
        }
        if ack.run_id == self.run_id
            && Some(ack.request_id.as_str()) == self.request_id.as_deref()
            && ack.contact_epoch == self.contact_epoch
        {
            let ev = self.queue.evidence();
            assert!(self.queue.acknowledge(
                &ev.run_id,
                ev.request_id.as_deref(),
                &ev.contact_epoch
            ));
            AckOutcome::Confirmed(self.snapshot())
        } else {
            AckOutcome::Ignored {
                reason: StopError::StaleOrMismatchedAck,
                snapshot: self.snapshot(),
            }
        }
    }

    /// Captures the current [`StopSnapshot`], preserving `None` for `current_in_flight` and `completed`.
    pub fn snapshot(&self) -> StopSnapshot {
        StopSnapshot {
            status: self.queue.state(),
            contact: self.queue.contact(),
            run_id: self.run_id.clone(),
            request_id: self.request_id.clone(),
            contact_epoch: self.contact_epoch.clone(),
            dispatches: self.queue.dispatches().to_vec(),
            current_in_flight: self.queue.current_in_flight(),
            last_reported_in_flight: self.queue.last_reported_in_flight(),
            completed: self.queue.completed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_empty_and_whitespace_tokens() {
        assert_eq!(StopAck::new("", "req-1", "ep-1"), Err(StopError::EmptyRunId));
        assert_eq!(
            StopAck::new("run-1", "   ", "ep-1"),
            Err(StopError::EmptyRequestId)
        );
        assert_eq!(
            StopAck::new("run-1", "req-1", "\t\n"),
            Err(StopError::EmptyContactEpoch)
        );

        assert!(matches!(
            NativeStopAdapter::new(" ", "ep-1"),
            Err(StopError::EmptyRunId)
        ));
        assert!(matches!(
            NativeStopAdapter::new("run-1", ""),
            Err(StopError::EmptyContactEpoch)
        ));
    }

    #[test]
    fn from_queue_binds_existing_queue_epochs() {
        let mut q = FixtureQueue::two_step_fixture();
        let expected_run = q.run_id().to_owned();
        let expected_epoch = q.contact_epoch().to_owned();
        assert!(q.stop());
        let expected_req = q.request_id().unwrap().to_owned();

        let mut adapter = NativeStopAdapter::from_queue(q);
        let tok = adapter.active_request_token().expect("active token");
        assert_eq!(tok.run_id, expected_run);
        assert_eq!(tok.request_id, expected_req);
        assert_eq!(tok.contact_epoch, expected_epoch);

        let ack = StopAck::new(expected_run, expected_req, expected_epoch).unwrap();
        assert!(matches!(adapter.acknowledge(&ack), AckOutcome::Confirmed(_)));
    }

    #[test]
    fn stop_disconnect_reconnect_and_ack_lifecycle() {
        let mut adapter = NativeStopAdapter::new("run-a", "ep-1").unwrap();
        assert_eq!(adapter.dispatch_next().as_deref(), Some("first"));
        assert!(adapter.record_activity(2));

        let tok = adapter.request_stop("req-1").unwrap();
        assert_eq!(tok.run_id, "run-a");
        assert_eq!(tok.request_id, "req-1");
        assert_eq!(tok.contact_epoch, "ep-1");

        // Duplicate stop is rejected without mutating request_id.
        assert_eq!(
            adapter.request_stop("req-2"),
            Err(StopError::InvalidTransition)
        );
        assert_eq!(adapter.dispatch_next(), None);

        // Reconnect while already connected leaves epoch unchanged.
        assert_eq!(adapter.reconnect("ep-unused").as_deref(), Ok("ep-1"));

        // Lose contact: activity ignored, token unavailable, ack ignored.
        adapter.lose_contact();
        assert!(!adapter.record_activity(5));
        assert_eq!(adapter.active_request_token(), None);
        let stale_ack = StopAck::new("run-a", "req-1", "ep-1").unwrap();
        assert!(matches!(
            adapter.acknowledge(&stale_ack),
            AckOutcome::Ignored {
                reason: StopError::ContactLost,
                ..
            }
        ));

        // Reconnect requires a new non-empty epoch.
        assert_eq!(adapter.reconnect(" "), Err(StopError::EmptyContactEpoch));
        assert_eq!(
            adapter.reconnect("ep-1"),
            Err(StopError::UnchangedEpochOnReconnect)
        );
        assert_eq!(adapter.reconnect("ep-2").as_deref(), Ok("ep-2"));

        // Pre-loss epoch ack is stale.
        assert!(matches!(
            adapter.acknowledge(&stale_ack),
            AckOutcome::Ignored {
                reason: StopError::StaleOrMismatchedAck,
                ..
            }
        ));

        // Matching live epoch confirms stop without reporting completion or in-flight count.
        let live_ack = StopAck::new("run-a", "req-1", "ep-2").unwrap();
        match adapter.acknowledge(&live_ack) {
            AckOutcome::Confirmed(snap) => {
                assert_eq!(snap.status, QueueState::StopConfirmed);
                assert_eq!(snap.contact, ContactState::Connected);
                assert_eq!(snap.dispatches, vec!["first"]);
                assert_eq!(snap.last_reported_in_flight, Some(2));
                assert_eq!(snap.current_in_flight, None);
                assert_eq!(snap.completed, None);
            }
            other => panic!("expected Confirmed, got {other:?}"),
        }

        // Duplicate/replay ack is ignored with AlreadyConfirmed.
        assert!(matches!(
            adapter.acknowledge(&live_ack),
            AckOutcome::Ignored {
                reason: StopError::AlreadyConfirmed,
                ..
            }
        ));

        // Reconnect after confirmation does not restart or clear historical confirmation.
        adapter.lose_contact();
        assert_eq!(adapter.reconnect("ep-3").as_deref(), Ok("ep-3"));
        let snap = adapter.snapshot();
        assert_eq!(snap.status, QueueState::StopConfirmed);
        assert_eq!(snap.completed, None);
        assert_eq!(snap.current_in_flight, None);
        assert_eq!(adapter.dispatch_next(), None);
    }
}
