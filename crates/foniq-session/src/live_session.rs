//! A project being edited while it plays: the edits of a [`ProjectSession`]
//! heard on a [`Transport`] as they are made.
//!
//! A change a single engine command carries (a fader, a pan, mute, solo, the
//! tempo, an effect's control or bypass) is sent as that command and heard at
//! once, with no gap. Any other edit, and every undo and redo, makes the engine
//! again from the new project and swaps it in, keeping the playhead, the loop
//! and the metronome: it takes the time the project takes to load, and a sound
//! device hears one silent block at the swap.

use foniq_engine::commands::EngineCommand;

use crate::{
    CommandError, ProjectCommand, ProjectSession, Reply, Transport, TransportCommand,
    TransportError, TransportState,
};

/// What a command did, whichever kind it was.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(untagged)]
pub enum LiveReply {
    Project(Reply),
    Transport(TransportState),
}

#[derive(Debug, Default)]
pub struct LiveSession {
    session: ProjectSession,
    transport: Option<Transport>,
}

impl LiveSession {
    pub fn new(session: ProjectSession) -> Self {
        Self {
            session,
            transport: None,
        }
    }

    pub fn session(&self) -> &ProjectSession {
        &self.session
    }

    pub fn transport(&mut self) -> Option<&mut Transport> {
        self.transport.as_mut()
    }

    /// Makes the transport of the project as it is now. A transport that was
    /// attached is replaced.
    pub fn start_transport(&mut self, sample_rate: u32) -> Result<&mut Transport, TransportError> {
        let transport = Transport::new(&self.session.project, self.session.path(), sample_rate)?;
        Ok(self.transport.insert(transport))
    }

    /// Takes the transport away, to drop it (and stop its device).
    pub fn stop_transport(&mut self) -> Option<Transport> {
        self.transport.take()
    }

    /// Edits the project and lets the transport hear it. A refused edit
    /// changes neither. If the edit was made but the engine could not follow,
    /// the reply says so in `detail`.
    pub fn apply(&mut self, command: ProjectCommand) -> Result<Reply, CommandError> {
        let heard = command.clone();
        let mut reply = self.session.apply(command)?;
        if let Some(transport) = self.transport.as_mut() {
            if let Err(error) = follow(&self.session, transport, &heard) {
                reply.detail = Some(format!("edited, but not heard: {error}"));
            }
        }
        Ok(reply)
    }

    pub fn apply_transport(
        &mut self,
        command: TransportCommand,
    ) -> Result<TransportState, TransportError> {
        self.transport
            .as_mut()
            .ok_or_else(|| TransportError::Device("there is no transport: start one first".into()))?
            .apply(command)
    }

    /// A command of either kind, read from JSON: the project's names and the
    /// transport's do not overlap.
    pub fn apply_json(&mut self, json: &str) -> Result<LiveReply, String> {
        match serde_json::from_str::<ProjectCommand>(json) {
            Ok(command) => self
                .apply(command)
                .map(LiveReply::Project)
                .map_err(|error| error.to_string()),
            Err(project_error) => {
                let command: TransportCommand = serde_json::from_str(json)
                    .map_err(|_| format!("not a command: {project_error}"))?;
                self.apply_transport(command)
                    .map(LiveReply::Transport)
                    .map_err(|error| error.to_string())
            }
        }
    }
}

/// Brings `transport` to what `session`'s project is after `command`.
fn follow(
    session: &ProjectSession,
    transport: &mut Transport,
    command: &ProjectCommand,
) -> Result<(), TransportError> {
    let project = &session.project;
    let track = |index: usize| project.tracks.get(index).map(|track| track.id);
    let light = match command {
        ProjectCommand::Save | ProjectCommand::SaveAs { .. } | ProjectCommand::Render { .. } => {
            return Ok(());
        }
        ProjectCommand::SetBpm { bpm } => return transport.set_tempo(*bpm),
        ProjectCommand::SetTrackGain { index, gain } => {
            track(*index).map(|id| EngineCommand::SetTrackGain(id, *gain))
        }
        ProjectCommand::SetTrackPan { index, pan } => {
            track(*index).map(|id| EngineCommand::SetTrackPan(id, *pan))
        }
        ProjectCommand::SetTrackMute { index, mute } => {
            track(*index).map(|id| EngineCommand::SetTrackMute(id, *mute))
        }
        ProjectCommand::SetTrackSolo { index, solo } => {
            track(*index).map(|id| EngineCommand::SetTrackSolo(id, *solo))
        }
        ProjectCommand::SetEffectParam {
            index,
            effect_index,
            param,
            value,
        } => project.tracks.get(*index).and_then(|track| {
            track
                .effects
                .get(*effect_index)
                .map(|effect| EngineCommand::SetEffectParam {
                    track_id: track.id,
                    effect_id: effect.id,
                    param_index: *param,
                    value: *value,
                })
        }),
        ProjectCommand::SetEffectBypass {
            index,
            effect_index,
            bypass,
        } => project.tracks.get(*index).and_then(|track| {
            track
                .effects
                .get(*effect_index)
                .map(|effect| EngineCommand::SetEffectBypass {
                    track_id: track.id,
                    effect_id: effect.id,
                    bypass: *bypass,
                })
        }),
        _ => None,
    };
    // A full ring is no reason to lose the edit: make the engine again.
    let sent = match light {
        Some(engine_command) => transport.send(engine_command).is_ok(),
        None => false,
    };
    if sent {
        Ok(())
    } else {
        transport.rebuild(project, session.path())
    }
}
