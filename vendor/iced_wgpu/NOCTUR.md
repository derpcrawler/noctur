# iced_wgpu 0.14.0, changed for Noctur

This folder is iced_wgpu 0.14.0 as crates.io serves it, with a few changes. The workspace uses it in place of
the published crate through `[patch.crates-io]` in the top Cargo.toml, and leaves it out of its members, so
the project's lints do not run on it.

## The changes

`src/window/compositor.rs`, `configure_surface`: the window's surface is made with `COPY_SRC` as well as
`RENDER_ATTACHMENT` when the surface allows it. iced makes it with `RENDER_ATTACHMENT` only, so nothing can
read the frame while it is drawn. With `COPY_SRC`, a primitive's `render` can copy what is already drawn
from `target.texture()` and blur it (`crates/noctur-app/src/ui/frost.rs`). Where the surface does not allow
it, the surface is made with `RENDER_ATTACHMENT` only, and `frost.rs` sees that the frame cannot be copied and draws without
blur.

The same function records in `SURFACE_COPYABLE`, a static next to `Compositor`, whether the surface could
be made copyable, so that `frost.rs` knows it before the first frame and draws the first popup without blur
at once where it cannot.

`present` in the same file times the wait for the surface's next texture, the frame's rendering and
its presentation, and hands them to `FRAME_HOOK` when it is set; only the development build's frame log
(`crates/noctur-app/src/frame_log.rs`) sets it, and while it is not set nothing is timed.

`request` in the same file tries, on Windows, Vulkan, then Direct3D 12, then what wgpu chooses, each up to a
working device (`request_with`, the published `request`), and passes over one that draws on the processor;
`WGPU_BACKEND` set decides alone. Vulkan depends on the GPU's driver. Direct3D 12 uses DXC when
`dxcompiler.dll` lies beside the program (`dx12_compiler`), as the installer puts it: FXC, wgpu's default, takes
seconds for the app's shaders at each opening of the window.

`create_surface` in the same file presents, on Windows, a frame of the colour in `BASE_COLOR` before iced
shows the window. iced shows it before its first frame, and Windows fills it with white until then. The
app sets the colour before it opens a window.

`src/image/vector.rs`, `options`: an SVG opens nothing. The logos and icons of a subscription are drawn here, and
usvg by itself reads any file, device or network path that an SVG names in `href`. Of the pictures inside the
SVG as `data:` links only a PNG of at most 2048 pixels a side is drawn (`png_size`), the limit of
`crates/noctur-app/src/pictures.rs`, because it is unpacked whole. `cargo test -p iced_wgpu --lib` checks both.

The diff against the published crate is all in these two files. Pictures drawn
offscreen need no change: iced already makes their frame with `COPY_SRC`.

## On an iced update

1. Copy the new iced_wgpu from `~/.cargo/registry/src/*/iced_wgpu-<version>` (after a `cargo fetch` with the
   new version) over this folder, leaving out `.cargo-ok` and `Cargo.lock`.
2. Put the changes back: in `configure_surface` the `let copyable` block, the store into
   `SURFACE_COPYABLE` and `usage` in front of `surface.configure`, and the static itself; in `present` the
   timing around its three steps, with `FrameTimes` and `FRAME_HOOK` above it; `BASE_COLOR`, `clear` and its
   call in `create_surface`; `request` around `request_with`, with its `shader_compiler`, and `dx12_compiler`. If the surface is configured elsewhere by then, search for `TextureUsages::RENDER_ATTACHMENT`
   in `src/window`. In `src/image/vector.rs` `options`, `png_size` and `WIDEST` with the call in `load`, and the
   tests; search for `usvg::Options` in case an SVG is read elsewhere by then.
3. Check that a primitive's `render` still gets the frame as `target` after the render pass is ended
   (`src/lib.rs`, the loop over `need_render`), and that wgpu still has `TextureView::texture`.
4. Draw `state=settings scroll=110` with the picture tool and look at the band.

If iced makes the surface copyable itself one day, or lets an app choose the surface's usage, and lets an app
choose how an SVG is read, this folder and the `[patch.crates-io]` lines go.
