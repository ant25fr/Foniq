use super::*;

const RATE: f64 = 48_000.0;
const BLOCK: u32 = 512;

/// A block at a steady tempo, from sample `start`.
fn block_at(start: u64, bpm: f64, playing: bool) -> SyncBlock {
    let seconds = |sample: u64| sample as f64 / RATE;
    let beats = |sample: u64| seconds(sample) * bpm / 60.0;
    // A stopped playhead stays where it is: the block spans no time.
    let advance = if playing { u64::from(BLOCK) } else { 0 };
    SyncBlock {
        frames: BLOCK,
        playing,
        start_beat: beats(start),
        end_beat: beats(start + advance),
        start_seconds: seconds(start),
        end_seconds: seconds(start + advance),
    }
}

/// Plays `blocks` blocks from sample `from`, collecting every event with the
/// absolute sample it lands on.
fn run(
    sync: &mut MidiSync,
    from: u64,
    blocks: u64,
    bpm: f64,
    playing: bool,
) -> Vec<(u64, SyncMessage)> {
    let mut events = Vec::new();
    for index in 0..blocks {
        let start = from + if playing { index * u64::from(BLOCK) } else { 0 };
        sync.process(block_at(start, bpm, playing), &mut |event| {
            events.push((start + u64::from(event.frame), event.message));
        });
    }
    events
}

fn clocks(events: &[(u64, SyncMessage)]) -> Vec<u64> {
    events
        .iter()
        .filter(|(_, message)| *message == SyncMessage::Clock)
        .map(|(sample, _)| *sample)
        .collect()
}

fn clock_only() -> SyncSettings {
    SyncSettings {
        clock: true,
        ..SyncSettings::default()
    }
}

fn transport_and_clock() -> SyncSettings {
    SyncSettings {
        clock: true,
        transport: true,
        ..SyncSettings::default()
    }
}

#[test]
fn clock_is_24_pulses_per_beat_and_evenly_spaced() {
    let mut sync = MidiSync::new(clock_only());
    // 4 beats at 120 bpm is 2 seconds, 96 000 samples, 187.5 blocks.
    let events = run(&mut sync, 0, 188, 120.0, true);
    let ticks = clocks(&events);
    // Beats 0 to 4.0 inclusive of the start, so 96 pulses fall before the beat 4
    // line; the 188 blocks run a little past it.
    assert!(ticks.len() >= 96 && ticks.len() <= 98, "{}", ticks.len());
    // 120 bpm: a beat is 24 000 samples and a pulse 1 000.
    for pair in ticks.windows(2) {
        let gap = pair[1] as i64 - pair[0] as i64;
        assert!((999..=1001).contains(&gap), "gap {gap}");
    }
    assert_eq!(ticks[0], 0, "the first pulse is on the start");
}

#[test]
fn a_change_of_tempo_changes_the_pulse_spacing() {
    let mut sync = MidiSync::new(clock_only());
    let slow = clocks(&run(&mut sync, 0, 40, 60.0, true));
    // 60 bpm: a beat is 48 000 samples and a pulse 2 000.
    for pair in slow.windows(2) {
        let gap = pair[1] as i64 - pair[0] as i64;
        assert!((1999..=2001).contains(&gap), "gap {gap}");
    }
}

#[test]
fn a_stopped_device_is_told_where_the_playhead_moved() {
    let mut sync = MidiSync::new(transport_and_clock());
    // Open and stopped at the start: nothing to say.
    assert!(run(&mut sync, 0, 3, 120.0, false).is_empty());
    // The playhead is moved to beat 8 (4 s at 120 BPM): one Song Position, in
    // sixteenths, and not again while it stays there.
    let moved = 4 * 48_000;
    assert_eq!(
        run(&mut sync, moved, 3, 120.0, false)
            .iter()
            .map(|(_, message)| *message)
            .collect::<Vec<_>>(),
        vec![SyncMessage::SongPosition(32)]
    );
}

#[test]
fn the_song_position_of_a_stopped_playhead_follows_the_transport_setting() {
    let mut sync = MidiSync::new(clock_only());
    assert!(run(&mut sync, 0, 1, 120.0, false).is_empty());
    assert!(run(&mut sync, 4 * 48_000, 1, 120.0, false).is_empty());
    // Turned on later, it only notes where the playhead is.
    sync.set_settings(transport_and_clock());
    assert!(run(&mut sync, 4 * 48_000, 1, 120.0, false).is_empty());
}

#[test]
fn the_playhead_stopped_where_it_played_to_is_not_told_again() {
    let mut sync = MidiSync::new(transport_and_clock());
    let played = run(&mut sync, 0, 4, 120.0, true);
    assert_eq!(played[0].1, SyncMessage::Start);
    // It stops one block later, where the playhead stands: Stop, and no
    // Song Position for staying put.
    let stopped = run(&mut sync, 4 * 512, 3, 120.0, false);
    assert_eq!(stopped, vec![(4 * 512, SyncMessage::Stop)]);
}

#[test]
fn nothing_is_sent_while_stopped_or_when_everything_is_off() {
    let mut sync = MidiSync::new(transport_and_clock());
    assert!(run(&mut sync, 0, 20, 120.0, false).is_empty());
    let mut off = MidiSync::new(SyncSettings::default());
    assert!(run(&mut off, 0, 20, 120.0, true).is_empty());
    assert!(SyncSettings::default().is_silent());
}

#[test]
fn playing_from_the_top_says_start_then_pulses() {
    let mut sync = MidiSync::new(transport_and_clock());
    let events = run(&mut sync, 0, 4, 120.0, true);
    assert_eq!(events[0], (0, SyncMessage::Start));
    assert_eq!(events[1], (0, SyncMessage::Clock));
}

#[test]
fn playing_from_the_middle_says_song_position_then_continue() {
    let mut sync = MidiSync::new(transport_and_clock());
    // Beat 2 at 120 bpm is sample 48 000: 8 sixteenth notes.
    let events = run(&mut sync, 48_000, 2, 120.0, true);
    assert_eq!(events[0], (48_000, SyncMessage::SongPosition(8)));
    assert_eq!(events[1], (48_000, SyncMessage::Continue));
    assert!(events.iter().all(|(_, m)| *m != SyncMessage::Start));
    assert_eq!(events[2].1, SyncMessage::Clock);
}

#[test]
fn a_start_between_two_sixteenths_continues_on_the_next_one() {
    let mut sync = MidiSync::new(transport_and_clock());
    // Sample 50 000 is 8.33 sixteenths: the ninth starts at sample 54 000.
    let events = run(&mut sync, 50_000, 12, 120.0, true);
    assert_eq!(events[0], (50_000, SyncMessage::SongPosition(9)));
    let at = events
        .iter()
        .position(|(_, m)| *m == SyncMessage::Continue)
        .unwrap();
    assert!(events[at].0.abs_diff(54_000) <= 1, "{}", events[at].0);
    // Ahead of the pulse of its beat, and after the pulses before it.
    assert_eq!(events[at + 1].1, SyncMessage::Clock);
    assert!(events[at + 1].0.abs_diff(54_000) <= 1);
    assert!(events.windows(2).all(|pair| pair[0].0 <= pair[1].0));
}

#[test]
fn stopping_says_stop_once() {
    let mut sync = MidiSync::new(transport_and_clock());
    run(&mut sync, 0, 4, 120.0, true);
    assert!(sync.is_running());
    let stopped = run(&mut sync, 4 * 512, 3, 120.0, false);
    assert_eq!(stopped, vec![(4 * 512, SyncMessage::Stop)]);
    assert!(!sync.is_running());
}

#[test]
fn a_jump_while_playing_stops_relocates_and_continues() {
    let mut sync = MidiSync::new(transport_and_clock());
    run(&mut sync, 0, 4, 120.0, true);
    // Playback was at sample 2 048; it jumps to sample 96 000 (beat 4).
    let events = run(&mut sync, 96_000, 1, 120.0, true);
    let messages: Vec<SyncMessage> = events.iter().map(|(_, m)| *m).take(3).collect();
    assert_eq!(
        messages,
        vec![
            SyncMessage::Stop,
            SyncMessage::SongPosition(16),
            SyncMessage::Continue
        ]
    );
    assert!(clocks(&events).iter().all(|&sample| sample >= 96_000));
}

#[test]
fn pulses_do_not_skip_or_double_across_block_edges() {
    let mut whole = MidiSync::new(clock_only());
    let all = clocks(&run(&mut whole, 0, 94, 123.0, true));
    // Every pulse index once, in order: the gaps never fall under half a pulse.
    let pulse = RATE * 60.0 / 123.0 / 24.0;
    for pair in all.windows(2) {
        let gap = (pair[1] - pair[0]) as f64;
        assert!((gap - pulse).abs() <= 1.0, "gap {gap} against {pulse}");
    }
}

#[test]
fn messages_encode_to_the_bytes_of_the_standard() {
    let mut bytes = [0u8; MAX_MESSAGE_BYTES];
    assert_eq!(SyncMessage::Clock.encode(&mut bytes), 1);
    assert_eq!(bytes[0], 0xF8);
    SyncMessage::Start.encode(&mut bytes);
    assert_eq!(bytes[0], 0xFA);
    SyncMessage::Continue.encode(&mut bytes);
    assert_eq!(bytes[0], 0xFB);
    SyncMessage::Stop.encode(&mut bytes);
    assert_eq!(bytes[0], 0xFC);
    assert_eq!(SyncMessage::SongPosition(0x1234).encode(&mut bytes), 3);
    assert_eq!(&bytes[..3], &[0xF2, 0x34, 0x24]);
    let time = Timecode {
        hours: 1,
        minutes: 2,
        seconds: 3,
        frames: 4,
    };
    let length = SyncMessage::FullFrame(time, TimecodeRate::Fps25).encode(&mut bytes);
    assert_eq!(length, 10);
    assert_eq!(
        &bytes[..10],
        &[0xF0, 0x7F, 0x7F, 0x01, 0x01, 0x21, 2, 3, 4, 0xF7]
    );
    assert!(bytes[1..9].iter().all(|byte| *byte < 0x80));
}

#[test]
fn timecode_counts_frames_without_dropping_at_25_and_24() {
    let time = timecode_from_frames(90 * 25, TimecodeRate::Fps25);
    assert_eq!(
        (time.hours, time.minutes, time.seconds, time.frames),
        (0, 1, 30, 0)
    );
    let time = timecode_from_frames(24 * 3600 * 2 + 5, TimecodeRate::Fps24);
    assert_eq!((time.hours, time.frames), (2, 5));
    // It wraps at 24 hours.
    let day = timecode_from_frames(24 * 3600 * 25, TimecodeRate::Fps25);
    assert_eq!(day.hours, 0);
}

#[test]
fn drop_frame_skips_two_numbers_a_minute_except_every_tenth() {
    let at = |frames| {
        let t = timecode_from_frames(frames, TimecodeRate::Fps2997Drop);
        (t.hours, t.minutes, t.seconds, t.frames)
    };
    assert_eq!(at(1799), (0, 0, 59, 29));
    assert_eq!(at(1800), (0, 1, 0, 2), "numbers 0 and 1 are dropped");
    assert_eq!(at(17_981), (0, 9, 59, 29));
    assert_eq!(at(17_982), (0, 10, 0, 0), "the tenth minute drops nothing");
    assert_eq!(at(17_982 + 1_800), (0, 11, 0, 2));
}

#[test]
fn quarter_frames_round_trip_through_a_reader_for_every_rate() {
    for rate in TimecodeRate::ALL {
        let time = Timecode {
            hours: 23,
            minutes: 59,
            seconds: 58,
            frames: 12,
        };
        let mut reader = QuarterFrameReader::default();
        let mut result = None;
        for piece in 0..8 {
            result = reader.push(quarter_frame_data(piece, time, rate));
        }
        assert_eq!(result, Some((time, rate)), "{rate:?}");
    }
}

#[test]
fn time_code_runs_at_four_pieces_per_frame_and_says_the_time_of_its_first_piece() {
    let rate = TimecodeRate::Fps25;
    let mut sync = MidiSync::new(SyncSettings {
        mtc: Some(rate),
        ..SyncSettings::default()
    });
    // One second: 25 frames, 100 pieces.
    let blocks = (RATE as u64 / u64::from(BLOCK)) + 1;
    let events = run(&mut sync, 0, blocks, 120.0, true);
    let pieces: Vec<(u64, u8)> = events
        .iter()
        .filter_map(|(sample, message)| match message {
            SyncMessage::QuarterFrame(data) => Some((*sample, *data)),
            _ => None,
        })
        .collect();
    assert!(pieces.len() >= 100, "{}", pieces.len());
    // The first message is a full frame, at zero.
    assert_eq!(
        events[0].1,
        SyncMessage::FullFrame(timecode_from_frames(0, rate), rate)
    );
    // Pieces are 480 samples apart (48 000 / 100).
    for pair in pieces.windows(2) {
        let gap = pair[1].0 as i64 - pair[0].0 as i64;
        assert!((479..=481).contains(&gap), "gap {gap}");
    }
    // They arrive in order 0 to 7, and each cycle reads back as the frame
    // number of its first piece, two frames before the cycle ends.
    let mut reader = QuarterFrameReader::default();
    let mut cycle = 0u64;
    for (index, (_, data)) in pieces.iter().enumerate() {
        assert_eq!(usize::from(data >> 4), index % 8);
        if let Some((time, read_rate)) = reader.push(*data) {
            assert_eq!(read_rate, rate);
            assert_eq!(time, timecode_from_frames(cycle * 2, rate));
            cycle += 1;
        }
    }
    assert!(cycle >= 12, "{cycle} complete cycles");
}

#[test]
fn time_code_starts_on_a_whole_cycle_after_a_locate() {
    let rate = TimecodeRate::Fps30;
    let mut sync = MidiSync::new(SyncSettings {
        mtc: Some(rate),
        ..SyncSettings::default()
    });
    // A start in the middle of a cycle: sample 10 000 is 6.25 frames in.
    let events = run(&mut sync, 10_000, 8, 120.0, true);
    let first_piece = events
        .iter()
        .find_map(|(_, message)| match message {
            SyncMessage::QuarterFrame(data) => Some(*data),
            _ => None,
        })
        .unwrap();
    assert_eq!(first_piece >> 4, 0, "a cycle starts on piece 0");
    let SyncMessage::FullFrame(time, _) = events[0].1 else {
        panic!("a full frame comes first, got {:?}", events[0]);
    };
    assert_eq!(time, timecode_from_frames(6, rate));
}

#[test]
fn the_offset_moves_the_time_code_by_an_hour() {
    let rate = TimecodeRate::Fps25;
    let mut sync = MidiSync::new(SyncSettings {
        mtc: Some(rate),
        mtc_offset_seconds: 3600.0,
        ..SyncSettings::default()
    });
    let events = run(&mut sync, 0, 2, 120.0, true);
    let SyncMessage::FullFrame(time, _) = events[0].1 else {
        panic!("a full frame comes first");
    };
    assert_eq!(
        (time.hours, time.minutes, time.seconds, time.frames),
        (1, 0, 0, 0)
    );
}

#[test]
fn settings_survive_a_round_trip_and_an_old_file_reads_as_silent() {
    let settings = SyncSettings {
        clock: true,
        transport: true,
        mtc: Some(TimecodeRate::Fps2997Drop),
        mtc_offset_seconds: 3600.0,
    };
    let json = serde_json::to_string(&settings).unwrap();
    assert_eq!(
        serde_json::from_str::<SyncSettings>(&json).unwrap(),
        settings
    );
    assert!(serde_json::from_str::<SyncSettings>("{}")
        .unwrap()
        .is_silent());
}
