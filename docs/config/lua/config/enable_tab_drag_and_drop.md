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
* Pull a tab out of the tab bar to pick it up. On Wayland and macOS, a preview
  of the tab then follows the pointer, and you can:
    * drop it onto the tab bar of any WezTerm window to move it there; a
      marker shows where it will be inserted,
    * drop it anywhere else on another WezTerm window to move it to the end
      of that window's tabs (handy when that window's tab bar is hidden by
      [hide_tab_bar_if_only_one_tab](hide_tab_bar_if_only_one_tab.md)),
    * or drop it outside of WezTerm's windows, or onto its own window away
      from the tab bar, to move it into a new window of its own.

  Moving a window's last tab into another window closes the now empty window.
* On X11 and Windows there is no preview: releasing a tab outside of the tab
  bar moves it into a new window, placed under the pointer.

Wayland doesn't let applications position their windows, so there the
compositor picks where a new window goes.

Tabs whose panes belong to a remote multiplexer domain (unix, SSH or TLS
domains) can be reordered but not moved between windows, as the multiplexer
server has no way to move a tab between windows.

Set it to `false` to turn dragging off:

```lua
config.enable_tab_drag_and_drop = false
```
