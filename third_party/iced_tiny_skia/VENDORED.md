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

- `src/engine.rs`, `draw_primitive`: a stroke is culled by its path's bounds
  widened by half the stroke's width. A straight vertical or horizontal line
  has bounds with no width or no height, so upstream skipped it: grid lines,
  strings and fret wires vanished in software rendering. Covered by the same
  test file.

On an update, check whether the clip bounds carry the transformation, and
whether strokes are still culled by their bare path bounds, before carrying
these over.
