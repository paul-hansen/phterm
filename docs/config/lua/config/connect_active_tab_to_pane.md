---
tags:
  - appearance
  - tab_bar
---

# `connect_active_tab_to_pane = true`

{{since('nightly')}}

When the [fancy tab bar](use_fancy_tab_bar.md) is in use, draw the active tab
in the terminal's background color, with rounded top corners and curves at
its base that flow into the pane below it, as in Chrome. Inactive tabs have no
background of their own until the mouse is over them, when they are shown as
a rounded pill in the `inactive_tab_hover` color.

The active tab has a faint lighter rim along its top edge and rounded corners
(a faint darker one for light color schemes), so that it reads as raised.

In this style, the `bg_color` of `colors.tab_bar.active_tab` is not used, since
the active tab always matches the terminal's background.

The tab bar's colors are derived from your color scheme, unless you set them
yourself: the tab bar is a shade darker than the terminal background,
inactive tab titles are a dimmed version of the text color, and hovering a
tab lifts it slightly. Any of `colors.tab_bar`'s colors, and
[window_frame](window_frame.md)'s `active_titlebar_bg`/`inactive_titlebar_bg`
and `active_titlebar_fg`/`inactive_titlebar_fg`, that you do set are used
instead.

Set it to `false` for the previous style:

```lua
config.connect_active_tab_to_pane = false
```
