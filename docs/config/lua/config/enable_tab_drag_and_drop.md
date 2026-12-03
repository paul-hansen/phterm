---
tags:
  - tab_bar
  - mouse
---

# `enable_tab_drag_and_drop = true`

{{since('nightly')}}

When enabled, tabs can be dragged with the left mouse button:

* Drag a tab along the tab bar to reorder it. The tab follows the pointer and
  the other tabs move out of its way.
* Drag a tab out of the tab bar (up or down, or past either side of the
  window) and release it to move it into a new window. The window's last tab
  can't be torn off. On X11, macOS and Windows the new window is placed under
  the pointer. Wayland doesn't let applications position their windows, so
  the compositor picks where it goes.

Tabs whose panes belong to a remote multiplexer domain (unix, SSH or TLS
domains) can be reordered but not torn off, as the multiplexer server has no
way to move a tab between windows.

Set it to `false` to turn dragging off:

```lua
config.enable_tab_drag_and_drop = false
```
