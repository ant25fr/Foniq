# CPAL 0.16.0

Source: crates.io cpal 0.16.0, unchanged but for what follows. License:
Apache-2.0, preserved in LICENSE. The workspace uses it through
`[patch.crates-io]`.

Local change, ALSA output only (`src/host/alsa/mod.rs`, `src/lib.rs`):

- every underrun the backend recovers from is counted in
  `ALSA_OUTPUT_UNDERRUNS`; upstream recovers without telling the application;
- an underrun that `poll()` reports as POLLERR prepares the stream again, where
  upstream reported an error and polled the stopped stream anew.

A dead-code warning of one platform marker is silenced, as a copy in the
workspace shows the warnings a registry crate hides.

On a CPAL update, check whether upstream reports underruns itself before
carrying these over.

`../cpal` holds an unrelated copy of 0.18.2 that no manifest refers to.
