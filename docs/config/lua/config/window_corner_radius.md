---
tags:
  - appearance
---
# `window_corner_radius = 6.0`

{{since('nightly')}}

The radius of the window's rounded corners, in pixels at 96 dpi; it is
scaled along with the window on high-dpi screens. Set it to `0` for square
corners.

It applies on Wayland when WezTerm draws the window's border itself, which
is when [window_decorations](window_decorations.md) includes `RESIZE` but
not `TITLE`, for example `"INTEGRATED_BUTTONS|RESIZE"`. The default matches
the corners of KDE Plasma's Breeze window decoration. The corners are square
while the window is maximized or fullscreen.

```lua
config.window_corner_radius = 10
```
