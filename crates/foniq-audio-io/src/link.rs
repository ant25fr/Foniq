//! Ableton Link: the tempo and the start and stop of the transport shared
//! with other apps on the network.
//!
//! This follows the tempo and the play state of the session, from the
//! interface's thread: it does not lock the beat to the other peers' bars
//! (no phase alignment), so a start lands where it is asked, not on the next
//! shared downbeat.

use rusty_link::{AblLink, SessionState};

/// A tempo is the same when it differs by less than this, in BPM.
const TEMPO_EPSILON: f64 = 0.005;
/// The tempos Link carries.
pub const MIN_BPM: f64 = 20.0;
pub const MAX_BPM: f64 = 999.0;

/// What the session and this app last agreed on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Agreed {
    pub bpm: f64,
    pub playing: bool,
}

/// What the session holds now, or what this app holds now.
pub type State = Agreed;

/// What a round of [`reconcile`] asks for.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reconciled {
    pub agreed: Agreed,
    /// The session moved: this app should take the tempo.
    pub take_bpm: Option<f64>,
    /// The session started or stopped: this app should too.
    pub take_playing: Option<bool>,
    /// This app moved: the session should take the tempo.
    pub give_bpm: Option<f64>,
    pub give_playing: Option<bool>,
}

fn differs(a: f64, b: f64) -> bool {
    (a - b).abs() > TEMPO_EPSILON
}

/// Compares the session and this app with what they last agreed on. A
/// change on one side crosses to the other; when both changed since, the
/// session wins, as in Link's own apps.
pub fn reconcile(agreed: Agreed, local: State, session: State) -> Reconciled {
    let mut out = Reconciled {
        agreed,
        take_bpm: None,
        take_playing: None,
        give_bpm: None,
        give_playing: None,
    };
    let session_bpm = session.bpm.clamp(MIN_BPM, MAX_BPM);
    if differs(session_bpm, agreed.bpm) {
        out.take_bpm = (differs(session_bpm, local.bpm)).then_some(session_bpm);
        out.agreed.bpm = session_bpm;
    } else if differs(local.bpm, agreed.bpm) {
        let bpm = local.bpm.clamp(MIN_BPM, MAX_BPM);
        out.give_bpm = Some(bpm);
        out.agreed.bpm = bpm;
    }
    if session.playing != agreed.playing {
        out.take_playing = (session.playing != local.playing).then_some(session.playing);
        out.agreed.playing = session.playing;
    } else if local.playing != agreed.playing {
        out.give_playing = Some(local.playing);
        out.agreed.playing = local.playing;
    }
    out
}

/// What a round remembers of the last ones.
#[derive(Debug, Clone, Copy)]
pub struct Follower {
    agreed: Agreed,
    /// This app's tempo when it last could not take the session's.
    declined: Option<f64>,
}

impl Follower {
    pub fn new(agreed: Agreed) -> Self {
        Self {
            agreed,
            declined: None,
        }
    }

    /// One [`reconcile`] with what was agreed. A tempo this app kept because
    /// it could not take the session's is not one it set: given back, it
    /// would override every other app.
    pub fn round(&mut self, local: State, session: State) -> Reconciled {
        let mut seen = local;
        if let Some(kept) = self.declined {
            if differs(local.bpm, kept) {
                self.declined = None;
            } else {
                seen.bpm = self.agreed.bpm;
            }
        }
        let result = reconcile(self.agreed, seen, session);
        self.agreed = result.agreed;
        if result.take_bpm.is_some() || result.give_bpm.is_some() {
            self.declined = None;
        }
        result
    }

    /// The session's tempo could not be taken: this app stays at `kept`.
    pub fn decline_bpm(&mut self, kept: f64) {
        self.declined = Some(kept);
    }

    /// The session's tempo still to be taken, after a [`Self::decline_bpm`].
    pub fn waiting_bpm(&self) -> Option<f64> {
        self.declined.map(|_| self.agreed.bpm)
    }
}

/// A Link session this app has joined.
pub struct LinkSession {
    link: AblLink,
    state: SessionState,
    follower: Follower,
}

impl LinkSession {
    /// Joins (or starts) a session at `bpm`, sharing start and stop.
    pub fn join(bpm: f64) -> Self {
        let bpm = bpm.clamp(MIN_BPM, MAX_BPM);
        let link = AblLink::new(bpm);
        link.enable_start_stop_sync(true);
        // Offline, the session is made but never enabled: no socket opens.
        link.enable(!foniq_core::offline::is_offline());
        Self {
            link,
            state: SessionState::new(),
            follower: Follower::new(Agreed {
                bpm,
                playing: false,
            }),
        }
    }

    /// See [`Follower::decline_bpm`].
    pub fn decline_bpm(&mut self, kept: f64) {
        self.follower.decline_bpm(kept);
    }

    /// See [`Follower::waiting_bpm`].
    pub fn waiting_bpm(&self) -> Option<f64> {
        self.follower.waiting_bpm()
    }

    /// How many other apps are in the session.
    pub fn peers(&self) -> u64 {
        self.link.num_peers()
    }

    /// One round: reads the session, and hands back what this app is to
    /// take from it; what this app changed is given to the session.
    pub fn sync(&mut self, local: State) -> Reconciled {
        self.link.capture_app_session_state(&mut self.state);
        let session = State {
            bpm: self.state.tempo(),
            playing: self.state.is_playing(),
        };
        let result = self.follower.round(local, session);
        if result.give_bpm.is_some() || result.give_playing.is_some() {
            let now = self.link.clock_micros();
            if let Some(bpm) = result.give_bpm {
                self.state.set_tempo(bpm, now);
            }
            if let Some(playing) = result.give_playing {
                self.state.set_is_playing(playing, now);
            }
            self.link.commit_app_session_state(&self.state);
        }
        result
    }
}

impl Drop for LinkSession {
    fn drop(&mut self) {
        self.link.enable(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT_120: Agreed = Agreed {
        bpm: 120.0,
        playing: false,
    };

    #[test]
    fn nothing_changed_asks_for_nothing() {
        let r = reconcile(AT_120, AT_120, AT_120);
        assert_eq!(r.take_bpm, None);
        assert_eq!(r.give_bpm, None);
        assert_eq!(r.take_playing, None);
        assert_eq!(r.give_playing, None);
        assert_eq!(r.agreed, AT_120);
    }

    #[test]
    fn a_tempo_set_in_the_session_is_taken_once() {
        let session = State {
            bpm: 140.0,
            ..AT_120
        };
        let r = reconcile(AT_120, AT_120, session);
        assert_eq!(r.take_bpm, Some(140.0));
        assert_eq!(r.give_bpm, None);
        // Next round, local follows and nothing more is asked.
        let local = State {
            bpm: 140.0,
            ..AT_120
        };
        let again = reconcile(r.agreed, local, session);
        assert_eq!((again.take_bpm, again.give_bpm), (None, None));
    }

    #[test]
    fn a_tempo_set_here_is_given_once() {
        let local = State {
            bpm: 90.0,
            ..AT_120
        };
        let r = reconcile(AT_120, local, AT_120);
        assert_eq!(r.give_bpm, Some(90.0));
        assert_eq!(r.take_bpm, None);
        // The session now shows it: no echo back.
        let session = State {
            bpm: 90.0,
            ..AT_120
        };
        let again = reconcile(r.agreed, local, session);
        assert_eq!((again.take_bpm, again.give_bpm), (None, None));
    }

    #[test]
    fn when_both_changed_the_session_wins() {
        let local = State {
            bpm: 90.0,
            ..AT_120
        };
        let session = State {
            bpm: 150.0,
            ..AT_120
        };
        let r = reconcile(AT_120, local, session);
        assert_eq!(r.take_bpm, Some(150.0));
        assert_eq!(r.give_bpm, None);
    }

    #[test]
    fn start_and_stop_cross_both_ways_without_echo() {
        let playing = State {
            playing: true,
            ..AT_120
        };
        let r = reconcile(AT_120, AT_120, playing);
        assert_eq!(r.take_playing, Some(true));
        let r2 = reconcile(r.agreed, playing, playing);
        assert_eq!((r2.take_playing, r2.give_playing), (None, None));
        // Here stops: given to the session.
        let r3 = reconcile(r2.agreed, AT_120, playing);
        assert_eq!(r3.give_playing, Some(false));
        assert_eq!(r3.take_playing, None);
    }

    #[test]
    fn a_tempo_that_could_not_be_taken_is_not_given_back() {
        let mut follower = Follower::new(AT_120);
        let session = State {
            bpm: 140.0,
            ..AT_120
        };
        assert_eq!(follower.round(AT_120, session).take_bpm, Some(140.0));
        follower.decline_bpm(120.0);
        let next = follower.round(AT_120, session);
        assert_eq!((next.take_bpm, next.give_bpm), (None, None));
        assert_eq!(follower.waiting_bpm(), Some(140.0));
        // A tempo set here afterwards is this app's own, and goes out.
        let local = State {
            bpm: 100.0,
            ..AT_120
        };
        assert_eq!(follower.round(local, session).give_bpm, Some(100.0));
        assert_eq!(follower.waiting_bpm(), None);
    }

    #[test]
    fn tempos_are_kept_in_what_link_carries() {
        let r = reconcile(
            AT_120,
            State {
                bpm: 5000.0,
                ..AT_120
            },
            AT_120,
        );
        assert_eq!(r.give_bpm, Some(MAX_BPM));
        let r = reconcile(AT_120, AT_120, State { bpm: 1.0, ..AT_120 });
        assert_eq!(r.take_bpm, Some(MIN_BPM));
    }

    /// Two sessions of this process find each other over the loopback
    /// network and carry the tempo and the start across. Run with
    /// `--ignored`: a CI without multicast cannot.
    #[test]
    #[ignore = "needs the loopback network"]
    fn two_peers_share_the_tempo_and_the_start() {
        let mut a = LinkSession::join(120.0);
        let mut b = LinkSession::join(100.0);
        std::thread::sleep(std::time::Duration::from_secs(3));
        assert_eq!((a.peers(), b.peers()), (1, 1));
        let a_local = State {
            bpm: 140.0,
            playing: true,
        };
        let _ = a.sync(a_local);
        std::thread::sleep(std::time::Duration::from_secs(2));
        let b_local = State {
            bpm: 100.0,
            playing: false,
        };
        let taken = b.sync(b_local);
        assert!(taken.take_bpm.is_some_and(|bpm| (bpm - 140.0).abs() < 0.05));
        assert_eq!(taken.take_playing, Some(true));
    }

    #[test]
    fn a_lone_session_keeps_the_tempo_given_to_it_and_leaves_cleanly() {
        let mut session = LinkSession::join(120.0);
        let mut local = State {
            bpm: 133.0,
            playing: true,
        };
        let first = session.sync(local);
        assert_eq!(first.give_bpm, Some(133.0));
        assert_eq!(first.give_playing, Some(true));
        // Read back from the session itself: nothing else to take or give.
        local.bpm = 133.0;
        let second = session.sync(local);
        assert_eq!(second.take_bpm, None);
        assert_eq!(second.give_bpm, None);
        assert_eq!(second.take_playing, None);
        assert_eq!(second.give_playing, None);
        drop(session);
    }
}
