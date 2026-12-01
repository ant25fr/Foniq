# signalsmith-stretch 0.1.3

Source: crates.io signalsmith-stretch 0.1.3, unchanged but for what follows.
Licenses: MIT, preserved in LICENSE.md, signalsmith-stretch/LICENSE.txt and
signalsmith-linear/LICENSE.txt. The workspace uses it through
`[patch.crates-io]`.

Local changes:

- `src/wrapper.cpp`: the stretcher is built with a fixed seed, where upstream
  takes one from `std::random_device`. Past a ratio of 2 it randomises phases,
  so no two renders of a sound were alike;
- `Cargo.toml`: the examples and their dependencies are left out, as are the
  command line tool, web demo and C++ tests of the bundled libraries.

On an update, check whether the wrapper offers a seed before carrying this over.
