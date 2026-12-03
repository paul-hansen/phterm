---
tags:
  - tab_bar
---
# `tab_max_width`

Specifies the maximum width that a tab can have in the
tab bar.

With the retro tab bar, and with the fancy tab bar when
[fixed_width_tabs](fixed_width_tabs.md) is `false`, titles are truncated to
this many glyphs.

{{since('nightly', inline=True)}} With the fancy tab bar and
[fixed_width_tabs](fixed_width_tabs.md) enabled (the default), every tab is
this many cells wide (plus its padding and close button) until there are too
many tabs to fit, at which point they shrink evenly.

Defaults to 16 glyphs in width.

```lua
config.tab_max_width = 16
```
