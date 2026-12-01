# iced_tiny_skia 0.13.0

Source: crates.io iced_tiny_skia 0.13.0, unchanged but for what follows.
License: MIT, as the iced repository states it; its text is in LICENSE. The
workspace uses it through `[patch.crates-io]`.

Local change:

- `src/lib.rs`, `Renderer::draw`: a group of primitives is clipped to its
  bounds *after* its transformation. Upstream left the transformation out, so a
  canvas inside a clipping layer (a scrolling area, say) and away from the
  window's corner lost its shapes in software rendering. Covered by
  `foniq-ui`'s `app/software_canvas_tests.rs`.

On an update, check whether the clip bounds carry the transformation before
carrying this over.
