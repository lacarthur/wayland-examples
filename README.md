A small collection of example Wayland clients made with the `wayland_client` crate.

# `display`

"Hello World" example. Merely binds the display and terminates.

# `registry`

Binds the registry and, prints out all the globals received.

# `basic_window`

Opens a resizable window, displaying a checkerboard pattern.

# `animation_example`

Opens a resizable window, and display an animation of a square bouncing inside.

# `keyboard_interaction`

Opens the same window as in `basic_window`. Pressing `ESC` closes it.

# `drag_square`

Opens a resizable window, containing a square. That square can be dragged around the window with the mouse, stopping at the edges.

# `two_windows`

Opens two resizable windows. One is white, the other is black. Clicking the white window switches the colors.

# `gpu_triangle`

Opens a resizable window and uses `wgpu` to draw a triangle in it.
