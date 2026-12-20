//! Ableton Link: the transport's tempo and start and stop shared with other
//! apps. Only the tempo and the play state follow; the beat is not locked to
//! the others' bars.

use foniq_audio_io::link::{LinkSession, State};

use crate::domains::transport::{tempo_text, TransportMsg};
use crate::state::PlaybackPhase;

use super::*;

#[derive(Default)]
pub(super) struct LinkState {
    pub on: bool,
    pub session: Option<LinkSession>,
}

impl LinkState {
    pub fn new(on: bool) -> Self {
        Self { on, session: None }
    }
}

impl App {
    /// One round with the Link session, joined on first use: what the
    /// session changed is applied to the transport; what the transport
    /// changed is given to the session.
    pub(super) fn poll_link(&mut self) -> Task<Message> {
        if !self.link.on {
            return Task::none();
        }
        let transport = &self.state.transport;
        let local = State {
            bpm: transport.bpm,
            playing: matches!(
                transport.playback,
                PlaybackPhase::Playing | PlaybackPhase::Starting
            ),
        };
        let session = self
            .link
            .session
            .get_or_insert_with(|| LinkSession::join(local.bpm));
        let round = session.sync(local);
        let mut tasks = Vec::new();
        if let Some(bpm) = round.take_bpm {
            tasks.push(
                self.update(Message::Transport(TransportMsg::BpmChanged(tempo_text(
                    bpm,
                )))),
            );
            tasks.push(self.update(Message::Transport(TransportMsg::BpmSubmit)));
        }
        match round.take_playing {
            Some(true) => tasks.push(self.update(Message::Transport(TransportMsg::Play))),
            Some(false) => tasks.push(self.update(Message::Transport(TransportMsg::Stop))),
            None => {}
        }
        Task::batch(tasks)
    }
}

#[cfg(test)]
mod tests {
    use super::super::*;

    #[test]
    fn link_is_off_until_asked_and_leaves_the_session_when_turned_off() {
        let mut app = super::super::test_support::app();
        let _ = app.update(Message::Tick);
        assert!(app.link.session.is_none(), "off: no session is joined");
        let _ = app.update(Message::SetLink(true));
        let _ = app.update(Message::Tick);
        assert!(app.link.session.is_some());
        let _ = app.update(Message::SetLink(false));
        assert!(app.link.session.is_none());
        assert!(!app.link.on);
    }

    #[test]
    fn a_tempo_set_here_stays_and_is_not_undone_by_the_session() {
        let mut app = super::super::test_support::app();
        let _ = app.update(Message::SetLink(true));
        let _ = app.update(Message::Tick);
        let _ = app.update(Message::Transport(
            crate::domains::transport::TransportMsg::BpmChanged("133".into()),
        ));
        let _ = app.update(Message::Transport(
            crate::domains::transport::TransportMsg::BpmSubmit,
        ));
        for _ in 0..3 {
            let _ = app.update(Message::Tick);
        }
        assert!((app.state.transport.bpm - 133.0).abs() < 0.01);
    }
}
