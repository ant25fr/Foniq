//! Bounded undo and redo, gestures and transactions.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::command::{HistoryCommand, HistoryOutcome};

/// One open edit that will either become one undo step or be rolled back.
#[derive(Debug)]
struct Transaction<S> {
    before: S,
    dirty_before: bool,
    changed: bool,
}

/// Runtime identity for one continuous pointer gesture. Every incremental
/// edit emitted while the pointer remains held carries the same id so the
/// history keeps the pre-gesture snapshot only once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UndoGestureId(u64);

impl UndoGestureId {
    pub fn new() -> Self {
        static NEXT_GESTURE_ID: AtomicU64 = AtomicU64::new(1);
        Self(NEXT_GESTURE_ID.fetch_add(1, Ordering::Relaxed))
    }
}

impl Default for UndoGestureId {
    fn default() -> Self {
        Self::new()
    }
}

/// The undo and redo stacks of snapshots `S`, each at most
/// [`Self::CAPACITY`] deep.
#[derive(Debug)]
pub struct UndoHistory<S> {
    pub undo: VecDeque<S>,
    pub redo: VecDeque<S>,
    last_gesture: Option<UndoGestureId>,
    /// A gesture taken back while the pointer was still down. Its later
    /// edits are refused so the pointer cannot bring it back.
    reverted_gesture: Option<UndoGestureId>,
    transaction: Option<Transaction<S>>,
}

impl<S> Default for UndoHistory<S> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: VecDeque::new(),
            last_gesture: None,
            reverted_gesture: None,
            transaction: None,
        }
    }
}

impl<S> UndoHistory<S> {
    pub const CAPACITY: usize = 100;

    pub fn push_undo(&mut self, snapshot: S) {
        self.last_gesture = None;
        self.undo.push_back(snapshot);
        if self.undo.len() > Self::CAPACITY {
            self.undo.pop_front();
        }
    }

    fn push_snapshot(&mut self, snapshot: S) {
        self.push_undo(snapshot);
        self.redo.clear();
    }

    pub fn push_edit(&mut self, snapshot: S, gesture: Option<UndoGestureId>) {
        if let Some(transaction) = &mut self.transaction {
            transaction.changed = true;
            self.last_gesture = None;
            return;
        }
        if gesture.is_some() && self.last_gesture == gesture {
            return;
        }
        self.push_snapshot(snapshot);
        self.last_gesture = gesture;
    }

    pub fn pop_undo(&mut self) -> Option<S> {
        self.last_gesture = None;
        self.undo.pop_back()
    }

    /// Takes back `gesture` as if it never happened: returns its pre-gesture
    /// snapshot for the caller to restore when it is the latest step, keeps
    /// it off the redo stack, and refuses its later edits.
    pub fn revert_gesture(&mut self, gesture: UndoGestureId) -> Option<S> {
        self.reverted_gesture = Some(gesture);
        if self.transaction.is_some() || self.last_gesture != Some(gesture) {
            return None;
        }
        self.pop_undo()
    }

    pub fn is_reverted(&self, gesture: UndoGestureId) -> bool {
        self.reverted_gesture == Some(gesture)
    }

    pub fn push_redo(&mut self, snapshot: S) {
        self.redo.push_back(snapshot);
        if self.redo.len() > Self::CAPACITY {
            self.redo.pop_front();
        }
    }

    pub fn pop_redo(&mut self) -> Option<S> {
        self.last_gesture = None;
        self.redo.pop_back()
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    /// Takes one step. `now` is the state as it is: it goes on the opposite
    /// stack, and the snapshot to put back is returned.
    pub fn run(&mut self, command: HistoryCommand, now: S) -> HistoryOutcome<S> {
        if self.transaction.is_some() {
            return HistoryOutcome::Busy;
        }
        match command {
            HistoryCommand::Undo => match self.pop_undo() {
                Some(snapshot) => {
                    self.push_redo(now);
                    HistoryOutcome::Restored(snapshot)
                }
                None => HistoryOutcome::NothingToDo,
            },
            HistoryCommand::Redo => match self.pop_redo() {
                Some(snapshot) => {
                    self.push_undo(now);
                    HistoryOutcome::Restored(snapshot)
                }
                None => HistoryOutcome::NothingToDo,
            },
        }
    }

    /// Open a transaction at the supplied pre-edit state. Nested
    /// transactions are deliberately rejected: an inner multi-edit operation
    /// simply participates in the already-open one.
    pub fn begin_transaction(&mut self, before: S, dirty_before: bool) -> bool {
        if self.transaction.is_some() {
            return false;
        }
        self.last_gesture = None;
        self.transaction = Some(Transaction {
            before,
            dirty_before,
            changed: false,
        });
        true
    }

    /// Commit every edit since `begin_transaction` as exactly one undo step.
    /// Returns whether the transaction contained an effective edit.
    pub fn commit_transaction(&mut self) -> bool {
        let Some(transaction) = self.transaction.take() else {
            return false;
        };
        if !transaction.changed {
            return false;
        }
        self.push_snapshot(transaction.before);
        true
    }

    /// Abandon the open transaction and return its pre-edit state for the
    /// application boundary to restore. History itself is left unchanged.
    pub fn abandon_transaction(&mut self) -> Option<(S, bool)> {
        self.last_gesture = None;
        self.transaction
            .take()
            .map(|transaction| (transaction.before, transaction.dirty_before))
    }

    pub fn transaction_active(&self) -> bool {
        self.transaction.is_some()
    }

    pub fn clear(&mut self) {
        self.undo.clear();
        self.redo.clear();
        self.last_gesture = None;
        self.transaction = None;
    }
}
