use super::*;

fn callback(slot: Arc<Mutex<Option<AudioEngine>>>) -> OutputCallback {
    OutputCallback::new(
        slot,
        StreamCpuLoad::default(),
        2,
        64,
        64,
        48_000,
        Arc::new(AudioInputBridge::new(64)),
    )
}

#[test]
fn a_panic_in_the_engine_silences_the_output_and_is_reported_once() {
    let slot = Arc::new(Mutex::new(None));
    let mut callback = callback(Arc::clone(&slot));
    let (reporter, events) = StreamEventReporter::channel();
    callback.reporter = Some(reporter);
    callback.panic_for_test = true;

    let mut data = vec![0.7_f32; 128];
    callback.process(&mut data);
    assert!(data.iter().all(|sample| *sample == 0.0));
    assert!(callback.engine_failed);
    assert_eq!(
        events.try_recv(),
        Ok(AudioStreamEvent::Error(ENGINE_PANIC_MESSAGE.into()))
    );

    // Later buffers stay silent without touching the engine again.
    data.fill(0.5);
    callback.process(&mut data);
    assert!(data.iter().all(|sample| *sample == 0.0));
    assert!(events.try_recv().is_err());

    // The owner can still take the engine out of a poisoned lock.
    let taken = slot
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .take();
    assert!(taken.is_none());
}

#[test]
fn without_an_engine_the_output_is_silent_and_nothing_is_reported() {
    let mut callback = callback(Arc::new(Mutex::new(None)));
    let (reporter, events) = StreamEventReporter::channel();
    callback.reporter = Some(reporter);
    let mut data = vec![0.3_f32; 128];
    callback.process(&mut data);
    assert!(data.iter().all(|sample| *sample == 0.0));
    assert!(!callback.engine_failed);
    assert!(events.try_recv().is_err());
}
