# wgpu-hal 30.0.1, as ProCraft builds it

The published crate with two changes, both for OpenGL ES and marked `ProCraft:`.

## Frames copied to the window in part (`src/gles/egl.rs`)

wgpu draws a frame into a picture of its own and copies all of it to the window as it
is presented. On a tablet's GPU (Mali-G57 MC2, 2560x1600) that copy and the drawing of the whole
canvas took 9 to 17 ms however little changed, so a stroke never kept up with a 90 Hz screen.

`Surface::set_damage` tells which part of the window the next frame changes, and `present` copies
only that (and what the window's image missed since it was last shown), where the driver has
`EGL_KHR_partial_update`. A frame that isn't told, or a driver without it, is copied whole as before.

## Textures shaders wrote, read by copies (`src/gles/queue.rs`)

A copy out of a texture reads it through a framebuffer, so the barrier before one, after a shader
wrote the texture as an image, takes in the framebuffer's reads too (`GL_FRAMEBUFFER_BARRIER_BIT`).

## Keeping it up

The examples and the crate's lock file are left out. To take a newer wgpu-hal, copy it here and
move the marked parts over.
