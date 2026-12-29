use super::*;

fn set(tracks: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<Ableton MajorVersion="5" Creator="Ableton Live 11.0">
 <LiveSet>
  <Tracks>{tracks}</Tracks>
  <MainTrack><DeviceChain><Mixer>
   <Tempo><Manual Value="128"/></Tempo>
   <TimeSignature><TimeSignatures><RemoteableTimeSignature>
     <Numerator Value="3"/><Denominator Value="4"/></RemoteableTimeSignature></TimeSignatures></TimeSignature>
  </Mixer></DeviceChain></MainTrack>
 </LiveSet>
</Ableton>"#
    )
}

const MIDI_TRACK: &str = r#"
<MidiTrack Id="5">
 <Name><EffectiveName Value="1-MIDI"/><UserName Value="Bass"/></Name>
 <Color Value="12"/>
 <DeviceChain>
  <Mixer>
   <On><Manual Value="true"/></On>
   <Speaker><Manual Value="true"/></Speaker>
   <Volume><Manual Value="0.5"/></Volume>
   <Pan><Manual Value="-1"/></Pan>
  </Mixer>
  <MainSequencer>
   <ClipTimeable><ArrangerAutomation><Events>
    <MidiClip Id="0" Time="8">
     <CurrentStart Value="8"/><CurrentEnd Value="12"/>
     <Loop><LoopStart Value="0"/><LoopEnd Value="2"/><StartRelative Value="0"/><LoopOn Value="true"/></Loop>
     <Name Value="Riff"/><Color Value="3"/>
     <Notes><KeyTracks>
      <KeyTrack Id="0"><Notes>
        <MidiNoteEvent Time="0" Duration="0.5" Velocity="100" IsEnabled="true"/>
        <MidiNoteEvent Time="1" Duration="0.5" Velocity="64.4" IsEnabled="true"/>
        <MidiNoteEvent Time="1.5" Duration="0.5" Velocity="90" IsEnabled="false"/>
      </Notes><MidiKey Value="36"/></KeyTrack>
      <KeyTrack Id="1"><Notes>
        <MidiNoteEvent Time="0.5" Duration="0.25" Velocity="127" IsEnabled="true"/>
      </Notes><MidiKey Value="48"/></KeyTrack>
     </KeyTracks></Notes>
    </MidiClip>
   </Events></ArrangerAutomation></ClipTimeable>
   <ClipSlotList><ClipSlot><ClipSlot><Value><MidiClip Id="1"/></Value></ClipSlot></ClipSlot></ClipSlotList>
  </MainSequencer>
 </DeviceChain>
</MidiTrack>"#;

const AUDIO_TRACK: &str = r#"
<AudioTrack Id="6">
 <Name><EffectiveName Value="Drums"/><UserName Value=""/></Name>
 <DeviceChain>
  <Mixer><On><Manual Value="true"/></On><Speaker><Manual Value="false"/></Speaker><Volume><Manual Value="1"/></Volume><Pan><Manual Value="0"/></Pan></Mixer>
  <MainSequencer><Sample><ArrangerAutomation><Events>
    <AudioClip Id="0" Time="0"/><AudioClip Id="1" Time="4"/>
  </Events></ArrangerAutomation></Sample></MainSequencer>
 </DeviceChain>
</AudioTrack>
<ReturnTrack Id="7"><Name><EffectiveName Value="A-Reverb"/></Name></ReturnTrack>"#;

fn gzip(text: &str) -> Vec<u8> {
    use std::io::Write;
    let mut out = Vec::new();
    let mut encoder = flate2::write::GzEncoder::new(&mut out, flate2::Compression::fast());
    encoder.write_all(text.as_bytes()).unwrap();
    encoder.finish().unwrap();
    out
}

#[test]
fn a_gzipped_set_gives_its_tempo_signature_tracks_and_midi_clips() {
    let text = set(&format!("{MIDI_TRACK}{AUDIO_TRACK}"));
    let imported = import_bytes(&gzip(&text), "Demo", 48_000).unwrap();
    let project = imported.project;
    assert_eq!(project.name, "Demo");
    assert_eq!(project.bpm, 128.0);
    assert_eq!(project.time_signatures.signature_at_bar(0).numerator(), 3);

    assert_eq!(project.tracks.len(), 2);
    assert_eq!(project.buses.len(), 1);
    assert_eq!(project.buses[0].name, "A-Reverb");
    let bass = &project.tracks[0];
    assert_eq!(bass.name, "Bass");
    assert_eq!(bass.kind, TrackKind::Midi);
    assert_eq!(bass.gain, 0.5);
    assert_eq!(bass.pan, 0.0);
    assert!(!bass.mute);
    let drums = &project.tracks[1];
    assert_eq!(drums.name, "Drums");
    assert!(drums.mute, "an off track switch is a mute");

    let clip = &project.arrange.note_clips[0];
    assert_eq!(clip.track_id, bass.id);
    assert_eq!(clip.name, "Riff");
    assert_eq!((clip.position_beats, clip.duration_beats), (8.0, 4.0));
    assert!(clip.loop_enabled);
    assert_eq!((clip.loop_start_beats, clip.loop_end_beats), (0.0, 2.0));
    // The disabled note is left out; the rest are in beat order.
    let notes: Vec<_> = clip.notes.iter().map(|n| (n.pitch, n.velocity)).collect();
    assert_eq!(notes, vec![(36, 100), (48, 127), (36, 64)]);
}

#[test]
fn what_is_left_out_is_counted() {
    let text = set(&format!("{MIDI_TRACK}{AUDIO_TRACK}"));
    let imported = import_bytes(text.as_bytes(), "Demo", 48_000).unwrap();
    assert_eq!(
        imported.skipped,
        Skipped {
            audio_clips: 2,
            session_clips: 1,
            ..Default::default()
        }
    );
    assert!(imported.skipped.summary().contains("2 audio clips"));
}

#[test]
fn what_is_not_a_live_set_is_an_error_never_a_panic() {
    let valid = gzip(&set(MIDI_TRACK));
    let mut damaged = vec![
        Vec::new(),
        b"hello".to_vec(),
        b"<Ableton/>".to_vec(),
        b"<Ableton><LiveSet/></Ableton>".to_vec(),
        b"<Project/>".to_vec(),
        vec![0x1f, 0x8b, 0, 0],
        valid[..valid.len() / 2].to_vec(),
    ];
    // A bit flipped in each part of the file.
    for at in (0..valid.len()).step_by(7) {
        let mut copy = valid.clone();
        copy[at] ^= 0x55;
        damaged.push(copy);
    }
    for bytes in damaged {
        let _ = import_bytes(&bytes, "x", 48_000);
    }
    assert!(import_bytes(b"<Ableton><LiveSet/></Ableton>", "x", 48_000).is_err());
}

#[test]
fn absurd_numbers_in_a_set_leave_sound_clips() {
    let text = set(
        r#"<MidiTrack><Name><UserName Value="T"/></Name><DeviceChain><MainSequencer><S><ArrangerAutomation><Events>
<MidiClip><CurrentStart Value="NaN"/><CurrentEnd Value="inf"/></MidiClip>
<MidiClip><CurrentStart Value="-5"/><CurrentEnd Value="1e300"/><Notes><KeyTracks><KeyTrack><Notes>
<MidiNoteEvent Time="1e300" Duration="1e300" Velocity="NaN"/><MidiNoteEvent Time="-1" Duration="1"/>
</Notes><MidiKey Value="9999"/></KeyTrack></KeyTracks></Notes></MidiClip>
</Events></ArrangerAutomation></S></MainSequencer></DeviceChain></MidiTrack>"#,
    );
    let project = import_bytes(text.as_bytes(), "x", 48_000).unwrap().project;
    for clip in &project.arrange.note_clips {
        assert!(clip.position_beats.is_finite() && clip.position_beats >= 0.0);
        assert!(clip.duration_beats.is_finite() && clip.duration_beats > 0.0);
        for note in &clip.notes {
            assert!(note.start_beat.is_finite() && note.duration_beats.is_finite());
            assert!(note.pitch <= 127 && note.velocity >= 1);
        }
    }
}

#[test]
fn solo_and_groups_come_across_and_no_group_holds_itself() {
    let track = |tag: &str, id: u32, name: &str, group: i32, solo: bool| {
        format!(
            r#"<{tag} Id="{id}"><Name><UserName Value="{name}"/></Name>
<TrackGroupId Value="{group}"/>
<DeviceChain><Mixer><SoloSink Value="{solo}"/></Mixer></DeviceChain></{tag}>"#
        )
    };
    let text = set(&[
        // Names itself: not joined. A group listed after its track is found.
        track("GroupTrack", 1, "Outer", 1, false),
        track("GroupTrack", 2, "Inner", 1, true),
        track("MidiTrack", 3, "Lead", 2, false),
        track("MidiTrack", 4, "Early", 9, false),
        track("GroupTrack", 9, "Late", -1, false),
        track("ReturnTrack", 10, "Verb", 1, false),
    ]
    .concat());

    let project = import_bytes(text.as_bytes(), "Groups", 48_000)
        .unwrap()
        .project;

    let all: Vec<_> = project.tracks.iter().chain(&project.buses).collect();
    let find = |name: &str| all.iter().find(|track| track.name == name).unwrap();
    assert_eq!(find("Outer").output, None);
    assert_eq!(find("Inner").output, Some(find("Outer").id));
    assert_eq!(find("Lead").output, Some(find("Inner").id));
    assert_eq!(find("Early").output, Some(find("Late").id));
    assert_eq!(find("Verb").output, None);
    assert!(find("Inner").solo);
    assert!(!find("Lead").solo);
}

#[test]
fn devices_and_moving_automation_are_said_to_be_left_out() {
    let envelope = |points: usize| {
        format!(
            "<AutomationEnvelope><Automation><Events>{}</Events></Automation></AutomationEnvelope>",
            "<FloatEvent/>".repeat(points)
        )
    };
    let text = set(&format!(
        r#"<MidiTrack><Name><UserName Value="T"/></Name>
<AutomationEnvelopes><Envelopes>{}{}</Envelopes></AutomationEnvelopes>
<DeviceChain><DeviceChain><Devices><Operator/><Reverb/></Devices></DeviceChain></DeviceChain>
</MidiTrack>"#,
        envelope(3),
        envelope(1),
    ));

    let skipped = import_bytes(text.as_bytes(), "x", 48_000).unwrap().skipped;

    assert_eq!((skipped.devices, skipped.automation), (2, 1));
    assert!(skipped.summary().contains("2 devices, 1 automation lanes"));
}
