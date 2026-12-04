use crate::customglyph::*;
use crate::tabbar::{TabBarItem, TabEntry};
use crate::termwindow::box_model::*;
use crate::termwindow::render::corners::*;

use crate::termwindow::render::window_buttons::{
    window_button_element, window_buttons_edge_padding,
};
use crate::termwindow::{UIItem, UIItemType};
use crate::utilsprites::RenderMetrics;
use config::{Dimension, DimensionContext, TabBarColors};
use std::rc::Rc;
use wezterm_font::LoadedFont;
use wezterm_term::color::{ColorAttribute, ColorPalette, SrgbaTuple};
use window::{IntegratedTitleButtonAlignment, IntegratedTitleButtonStyle};

const X_BUTTON: &[Poly] = &[
    Poly {
        path: &[
            PolyCommand::MoveTo(BlockCoord::One, BlockCoord::Zero),
            PolyCommand::LineTo(BlockCoord::Zero, BlockCoord::One),
        ],
        intensity: BlockAlpha::Full,
        style: PolyStyle::Outline,
    },
    Poly {
        path: &[
            PolyCommand::MoveTo(BlockCoord::Zero, BlockCoord::Zero),
            PolyCommand::LineTo(BlockCoord::One, BlockCoord::One),
        ],
        intensity: BlockAlpha::Full,
        style: PolyStyle::Outline,
    },
];

const LEFT_CHEVRON: &[Poly] = &[Poly {
    path: &[
        PolyCommand::MoveTo(BlockCoord::Frac(3, 4), BlockCoord::Zero),
        PolyCommand::LineTo(BlockCoord::Frac(1, 4), BlockCoord::Frac(1, 2)),
        PolyCommand::LineTo(BlockCoord::Frac(3, 4), BlockCoord::One),
    ],
    intensity: BlockAlpha::Full,
    style: PolyStyle::Outline,
}];

const RIGHT_CHEVRON: &[Poly] = &[Poly {
    path: &[
        PolyCommand::MoveTo(BlockCoord::Frac(1, 4), BlockCoord::Zero),
        PolyCommand::LineTo(BlockCoord::Frac(3, 4), BlockCoord::Frac(1, 2)),
        PolyCommand::LineTo(BlockCoord::Frac(1, 4), BlockCoord::One),
    ],
    intensity: BlockAlpha::Full,
    style: PolyStyle::Outline,
}];

/// A square, less the quarter of a circle centered on one of its corners.
/// These draw the concave curves that join the active tab to the pane, and
/// the parts of the tab bar outside of the active tab's rounded corners.
const SQUARE_MINUS_TOP_LEFT_DISC: &[Poly] = &[Poly {
    path: &[
        PolyCommand::MoveTo(BlockCoord::One, BlockCoord::Zero),
        PolyCommand::LineTo(BlockCoord::One, BlockCoord::One),
        PolyCommand::LineTo(BlockCoord::Zero, BlockCoord::One),
        PolyCommand::QuadTo {
            control: (BlockCoord::One, BlockCoord::One),
            to: (BlockCoord::One, BlockCoord::Zero),
        },
    ],
    intensity: BlockAlpha::Full,
    style: PolyStyle::Fill,
}];

const SQUARE_MINUS_TOP_RIGHT_DISC: &[Poly] = &[Poly {
    path: &[
        PolyCommand::MoveTo(BlockCoord::Zero, BlockCoord::Zero),
        PolyCommand::LineTo(BlockCoord::Zero, BlockCoord::One),
        PolyCommand::LineTo(BlockCoord::One, BlockCoord::One),
        PolyCommand::QuadTo {
            control: (BlockCoord::Zero, BlockCoord::One),
            to: (BlockCoord::Zero, BlockCoord::Zero),
        },
    ],
    intensity: BlockAlpha::Full,
    style: PolyStyle::Fill,
}];

const SQUARE_MINUS_BOTTOM_LEFT_DISC: &[Poly] = &[Poly {
    path: &[
        PolyCommand::MoveTo(BlockCoord::One, BlockCoord::One),
        PolyCommand::LineTo(BlockCoord::One, BlockCoord::Zero),
        PolyCommand::LineTo(BlockCoord::Zero, BlockCoord::Zero),
        PolyCommand::QuadTo {
            control: (BlockCoord::One, BlockCoord::Zero),
            to: (BlockCoord::One, BlockCoord::One),
        },
    ],
    intensity: BlockAlpha::Full,
    style: PolyStyle::Fill,
}];

const SQUARE_MINUS_BOTTOM_RIGHT_DISC: &[Poly] = &[Poly {
    path: &[
        PolyCommand::MoveTo(BlockCoord::Zero, BlockCoord::One),
        PolyCommand::LineTo(BlockCoord::Zero, BlockCoord::Zero),
        PolyCommand::LineTo(BlockCoord::One, BlockCoord::Zero),
        PolyCommand::QuadTo {
            control: (BlockCoord::Zero, BlockCoord::Zero),
            to: (BlockCoord::Zero, BlockCoord::One),
        },
    ],
    intensity: BlockAlpha::Full,
    style: PolyStyle::Fill,
}];

const PLUS_BUTTON: &[Poly] = &[
    Poly {
        path: &[
            PolyCommand::MoveTo(BlockCoord::Frac(1, 2), BlockCoord::Zero),
            PolyCommand::LineTo(BlockCoord::Frac(1, 2), BlockCoord::One),
        ],
        intensity: BlockAlpha::Full,
        style: PolyStyle::Outline,
    },
    Poly {
        path: &[
            PolyCommand::MoveTo(BlockCoord::Zero, BlockCoord::Frac(1, 2)),
            PolyCommand::LineTo(BlockCoord::One, BlockCoord::Frac(1, 2)),
        ],
        intensity: BlockAlpha::Full,
        style: PolyStyle::Outline,
    },
];

impl crate::TermWindow {
    pub fn invalidate_fancy_tab_bar(&mut self) {
        self.fancy_tab_bar.take();
    }

    pub fn build_fancy_tab_bar(&self, palette: &ColorPalette) -> anyhow::Result<ComputedElement> {
        let tab_bar_height = self.tab_bar_pixel_height()?;
        let font = self.fonts.title_font()?;
        let metrics = RenderMetrics::with_font_metrics(&font.metrics());
        let items = self.tab_bar.items();
        let FancyTabBarColors {
            tabs: colors,
            bar_bg: bar_bg_srgb,
            bar_fg,
        } = self.fancy_tab_bar_colors(palette);

        let mut left_status = vec![];
        let mut right_eles = vec![];
        let bar_colors = ElementColors {
            border: BorderColor::default(),
            bg: bar_bg_srgb.to_linear().into(),
            text: bar_fg.to_linear().into(),
        };
        let container_colors = if self.config.connect_active_tab_to_pane {
            // The tab bar background is painted separately, around the
            // active tab; see paint_tab_bar_around_active_tab
            ElementColors {
                bg: InheritableColor::Color(window::color::LinearRgba::TRANSPARENT),
                ..bar_colors.clone()
            }
        } else {
            bar_colors.clone()
        };
        let tab_vertical_alignment = if self.config.tab_bar_at_bottom {
            VerticalAlign::Top
        } else {
            VerticalAlign::Bottom
        };

        // With connect_active_tab_to_pane, the active tab takes on the color
        // of the terminal background and flows into the pane below it
        let connected = self.config.connect_active_tab_to_pane;
        //
        // The tab bar's own background is left out from behind the active
        // tab, which is instead filled the same way as the terminal's
        // background: in its color, at the same opacity, so that it matches
        // even when the window is translucent. When the window has a
        // background image, that is drawn under the whole window, so the
        // active tab is left clear for it to show through.
        let pane_bg = if self.window_background.is_empty() {
            palette
                .background
                .to_linear()
                .mul_alpha(self.config.window_background_opacity)
        } else {
            window::color::LinearRgba::TRANSPARENT
        };
        let bar_bg = bar_bg_srgb.to_linear();
        // The horizontal padding of a tab: half a cell, in whole pixels
        let tab_padding = (metrics.cell_size.width as f32 * 0.5).floor();
        // The same in both directions, in pixels, so that the corners are
        // round: a dimension in cells would be measured in cell heights
        // vertically, making the corners twice as tall as they are wide
        let corner_radius = tab_padding;
        let corner_size = Dimension::Pixels(corner_radius);
        // With connect_active_tab_to_pane, inactive tabs show as pills on
        // hover, floating `tab_gap` above the pane. Every tab is spaced
        // `tab_gap` from its neighbors, so a pill is the same distance from
        // the pane, from other pills, and from the sides of the active tab.
        // The curves at the base of the active tab reach further out than
        // that, but they're drawn beneath the tabs, so a pill's rounded
        // corner tucks in over them.
        //
        // Vertically, a tab is a line of text with a 1px border, and the
        // gaps and padding have to fit in what's left of the tab bar's
        // height. If they didn't, the active tab would hang down over the
        // top of the pane, which shows as a lighter line where the two
        // overlap when the window is translucent.
        let spare_height = (tab_bar_height - metrics.cell_size.height as f32 - 2.).max(0.);
        let tab_gap = if connected {
            (metrics.cell_size.height as f32 * 0.2)
                .round()
                .min((spare_height / 2.).floor())
        } else {
            0.
        };
        let (gap_left, gap_right) = ((tab_gap / 2.).floor(), (tab_gap / 2.).ceil());
        // The vertical padding of an inactive tab, in whole pixels so that
        // the active tab can match it exactly
        let tab_padding_v = ((spare_height - 2. * tab_gap) / 2.).floor().max(0.);
        // Any pixel left over goes on the side of the tabs away from the
        // pane, for every tab alike
        let tab_outer_gap = tab_gap + (spare_height - 2. * tab_gap - 2. * tab_padding_v).max(0.);
        // A pill's bottom corner nests inside the curve at the base of the
        // neighboring active tab, `tab_gap` away from it. Like nested
        // rounded corners elsewhere, the outer curve's radius is the inner
        // one's plus the gap, which puts both arcs on the same center so
        // that the gap between them stays even all the way around.
        let flare_radius = corner_radius + tab_gap;
        let rounded = |poly: &'static [Poly]| SizedPoly {
            width: corner_size,
            height: corner_size,
            poly,
        };

        let item_to_elem = |item: &TabEntry| -> Element {
            let element = Element::with_line(&font, &item.title, palette);

            let bg_color = item
                .title
                .get_cell(0)
                .and_then(|c| match c.attrs().background() {
                    ColorAttribute::Default => None,
                    col => Some(palette.resolve_bg(col)),
                });
            let fg_color = item
                .title
                .get_cell(0)
                .and_then(|c| match c.attrs().foreground() {
                    ColorAttribute::Default => None,
                    col => Some(palette.resolve_fg(col)),
                });

            let new_tab = colors.new_tab();
            let new_tab_hover = colors.new_tab_hover();
            let active_tab = colors.active_tab();
            let is_bottom = self.config.tab_bar_at_bottom;

            match item.item {
                TabBarItem::RightStatus
                | TabBarItem::LeftStatus
                | TabBarItem::None
                | TabBarItem::ScrollLeft
                | TabBarItem::ScrollRight => element
                    .item_type(UIItemType::TabBar(TabBarItem::None))
                    .line_height(Some(1.75))
                    .margin(BoxDimension {
                        left: Dimension::Cells(0.),
                        right: Dimension::Cells(0.),
                        top: Dimension::Cells(0.0),
                        bottom: Dimension::Cells(0.),
                    })
                    .padding(BoxDimension {
                        left: Dimension::Cells(0.5),
                        right: Dimension::Cells(0.),
                        top: Dimension::Cells(0.),
                        bottom: Dimension::Cells(0.),
                    })
                    .border(BoxDimension::new(Dimension::Pixels(0.)))
                    .colors(bar_colors.clone()),
                TabBarItem::NewTabButton if connected => {
                    // Shaped like an inactive tab: as tall, with the same
                    // rounded corners and gaps, and a background only
                    // under the mouse, but square around the plus
                    let glyph = (metrics.cell_size.height as f32 / 2.).round();
                    let pad =
                        tab_padding_v + ((metrics.cell_size.height as f32 - glyph) / 2.).floor();
                    let clear = window::color::LinearRgba::TRANSPARENT;
                    let hover_bg = new_tab_hover.bg_color.to_linear();
                    Element::new(
                        &font,
                        ElementContent::Poly {
                            line_width: metrics.underline_height.max(2),
                            poly: SizedPoly {
                                poly: PLUS_BUTTON,
                                width: Dimension::Pixels(glyph),
                                height: Dimension::Pixels(glyph),
                            },
                        },
                    )
                    .vertical_align(tab_vertical_alignment)
                    .item_type(UIItemType::TabBar(item.item.clone()))
                    .margin(BoxDimension {
                        left: Dimension::Pixels(gap_left),
                        right: Dimension::Pixels(gap_right),
                        top: Dimension::Pixels(if is_bottom { tab_gap } else { tab_outer_gap }),
                        bottom: Dimension::Pixels(if is_bottom { tab_outer_gap } else { tab_gap }),
                    })
                    .padding(BoxDimension::new(Dimension::Pixels(pad)))
                    .border(BoxDimension::new(Dimension::Pixels(1.)))
                    .border_corners(Some(Corners {
                        top_left: rounded(TOP_LEFT_ROUNDED_CORNER),
                        top_right: rounded(TOP_RIGHT_ROUNDED_CORNER),
                        bottom_left: rounded(BOTTOM_LEFT_ROUNDED_CORNER),
                        bottom_right: rounded(BOTTOM_RIGHT_ROUNDED_CORNER),
                    }))
                    .colors(ElementColors {
                        border: BorderColor::new(clear),
                        bg: clear.into(),
                        text: new_tab.fg_color.to_linear().into(),
                    })
                    .hover_colors(Some(ElementColors {
                        border: BorderColor::new(hover_bg),
                        bg: hover_bg.into(),
                        text: new_tab_hover.fg_color.to_linear().into(),
                    }))
                }
                TabBarItem::NewTabButton => Element::new(
                    &font,
                    ElementContent::Poly {
                        line_width: metrics.underline_height.max(2),
                        poly: SizedPoly {
                            poly: PLUS_BUTTON,
                            width: Dimension::Pixels(metrics.cell_size.height as f32 / 2.),
                            height: Dimension::Pixels(metrics.cell_size.height as f32 / 2.),
                        },
                    },
                )
                .vertical_align(VerticalAlign::Middle)
                .item_type(UIItemType::TabBar(item.item.clone()))
                .margin(BoxDimension {
                    left: Dimension::Cells(0.5),
                    right: Dimension::Cells(0.),
                    top: Dimension::Cells(0.2),
                    bottom: Dimension::Cells(0.),
                })
                .padding(BoxDimension {
                    left: Dimension::Cells(0.5),
                    right: Dimension::Cells(0.5),
                    top: Dimension::Cells(0.2),
                    bottom: Dimension::Cells(0.25),
                })
                .border(BoxDimension::new(Dimension::Pixels(1.)))
                .colors(ElementColors {
                    border: BorderColor::default(),
                    bg: new_tab.bg_color.to_linear().into(),
                    text: new_tab.fg_color.to_linear().into(),
                })
                .hover_colors(Some(ElementColors {
                    border: BorderColor::default(),
                    bg: new_tab_hover.bg_color.to_linear().into(),
                    text: new_tab_hover.fg_color.to_linear().into(),
                })),
                TabBarItem::Tab { active: true, .. } if connected => element
                    .vertical_align(tab_vertical_alignment)
                    .item_type(UIItemType::TabBar(item.item.clone()))
                    .margin(if is_bottom {
                        BoxDimension {
                            left: Dimension::Pixels(gap_left),
                            right: Dimension::Pixels(gap_right),
                            top: Dimension::Cells(0.),
                            bottom: Dimension::Pixels(tab_outer_gap),
                        }
                    } else {
                        BoxDimension {
                            left: Dimension::Pixels(gap_left),
                            right: Dimension::Pixels(gap_right),
                            top: Dimension::Pixels(tab_outer_gap),
                            bottom: Dimension::Cells(0.),
                        }
                    })
                    .padding(BoxDimension {
                        left: Dimension::Pixels(tab_padding),
                        right: Dimension::Pixels(tab_padding),
                        // Where an inactive tab has the gap between it and
                        // the pane, the active tab, which runs into the
                        // pane, has more padding instead, so that its title
                        // stays put when it's activated
                        top: Dimension::Pixels(if is_bottom {
                            tab_padding_v + tab_gap
                        } else {
                            tab_padding_v
                        }),
                        bottom: Dimension::Pixels(if is_bottom {
                            tab_padding_v
                        } else {
                            tab_padding_v + tab_gap
                        }),
                    })
                    // Square: paint_tab_bar_around_active_tab rounds its
                    // corners off by drawing the tab bar over them
                    .border(BoxDimension::new(Dimension::Pixels(1.)))
                    .colors(ElementColors {
                        border: BorderColor::new(pane_bg),
                        bg: pane_bg.into(),
                        text: fg_color
                            .unwrap_or_else(|| active_tab.fg_color.into())
                            .to_linear()
                            .into(),
                    }),
                TabBarItem::Tab { .. } if connected => element
                    .vertical_align(tab_vertical_alignment)
                    .item_type(UIItemType::TabBar(item.item.clone()))
                    // Inactive tabs float above the bottom of the tab bar
                    // and only get a background, as a pill, under the mouse
                    .margin(BoxDimension {
                        left: Dimension::Pixels(gap_left),
                        right: Dimension::Pixels(gap_right),
                        top: Dimension::Pixels(if is_bottom { tab_gap } else { tab_outer_gap }),
                        bottom: Dimension::Pixels(if is_bottom { tab_outer_gap } else { tab_gap }),
                    })
                    .padding(BoxDimension {
                        left: Dimension::Pixels(tab_padding),
                        right: Dimension::Pixels(tab_padding),
                        top: Dimension::Pixels(tab_padding_v),
                        bottom: Dimension::Pixels(tab_padding_v),
                    })
                    .border(BoxDimension::new(Dimension::Pixels(1.)))
                    .border_corners(Some(Corners {
                        top_left: rounded(TOP_LEFT_ROUNDED_CORNER),
                        top_right: rounded(TOP_RIGHT_ROUNDED_CORNER),
                        bottom_left: rounded(BOTTOM_LEFT_ROUNDED_CORNER),
                        bottom_right: rounded(BOTTOM_RIGHT_ROUNDED_CORNER),
                    }))
                    .colors({
                        let inactive_tab = colors.inactive_tab();
                        let clear = window::color::LinearRgba::TRANSPARENT;
                        ElementColors {
                            // The tab bar is already painted behind it
                            border: BorderColor::new(clear),
                            bg: clear.into(),
                            text: fg_color
                                .unwrap_or_else(|| inactive_tab.fg_color.into())
                                .to_linear()
                                .into(),
                        }
                    })
                    .hover_colors({
                        let hover = colors.inactive_tab_hover();
                        let bg = bg_color
                            .unwrap_or_else(|| hover.bg_color.into())
                            .to_linear();
                        Some(ElementColors {
                            border: BorderColor::new(bg),
                            bg: bg.into(),
                            text: fg_color
                                .unwrap_or_else(|| hover.fg_color.into())
                                .to_linear()
                                .into(),
                        })
                    }),
                TabBarItem::Tab { active, .. } if active => element
                    .vertical_align(tab_vertical_alignment)
                    .item_type(UIItemType::TabBar(item.item.clone()))
                    .margin(if is_bottom {
                        BoxDimension {
                            left: Dimension::Cells(0.),
                            right: Dimension::Cells(0.),
                            top: Dimension::Cells(0.),
                            bottom: Dimension::Cells(0.2),
                        }
                    } else {
                        BoxDimension {
                            left: Dimension::Cells(0.),
                            right: Dimension::Cells(0.),
                            top: Dimension::Cells(0.2),
                            bottom: Dimension::Cells(0.),
                        }
                    })
                    .padding(BoxDimension {
                        left: Dimension::Cells(0.5),
                        right: Dimension::Cells(0.5),
                        top: Dimension::Cells(0.25),
                        bottom: Dimension::Cells(0.25),
                    })
                    .border(BoxDimension::new(Dimension::Pixels(1.)))
                    .border_corners(Some(if is_bottom {
                        Corners {
                            top_left: SizedPoly::none(),
                            top_right: SizedPoly::none(),
                            bottom_left: SizedPoly {
                                width: Dimension::Cells(0.5),
                                height: Dimension::Cells(0.5),
                                poly: BOTTOM_LEFT_ROUNDED_CORNER,
                            },
                            bottom_right: SizedPoly {
                                width: Dimension::Cells(0.5),
                                height: Dimension::Cells(0.5),
                                poly: BOTTOM_RIGHT_ROUNDED_CORNER,
                            },
                        }
                    } else {
                        Corners {
                            top_left: SizedPoly {
                                width: Dimension::Cells(0.5),
                                height: Dimension::Cells(0.5),
                                poly: TOP_LEFT_ROUNDED_CORNER,
                            },
                            top_right: SizedPoly {
                                width: Dimension::Cells(0.5),
                                height: Dimension::Cells(0.5),
                                poly: TOP_RIGHT_ROUNDED_CORNER,
                            },
                            bottom_left: SizedPoly::none(),
                            bottom_right: SizedPoly::none(),
                        }
                    }))
                    .colors(ElementColors {
                        border: BorderColor::new(
                            bg_color
                                .unwrap_or_else(|| active_tab.bg_color.into())
                                .to_linear(),
                        ),
                        bg: bg_color
                            .unwrap_or_else(|| active_tab.bg_color.into())
                            .to_linear()
                            .into(),
                        text: fg_color
                            .unwrap_or_else(|| active_tab.fg_color.into())
                            .to_linear()
                            .into(),
                    }),
                TabBarItem::Tab { .. } => element
                    .vertical_align(tab_vertical_alignment)
                    .item_type(UIItemType::TabBar(item.item.clone()))
                    .margin(if is_bottom {
                        BoxDimension {
                            left: Dimension::Cells(0.),
                            right: Dimension::Cells(0.),
                            top: Dimension::Cells(0.),
                            bottom: Dimension::Cells(0.2),
                        }
                    } else {
                        BoxDimension {
                            left: Dimension::Cells(0.),
                            right: Dimension::Cells(0.),
                            top: Dimension::Cells(0.2),
                            bottom: Dimension::Cells(0.),
                        }
                    })
                    .padding(BoxDimension {
                        left: Dimension::Cells(0.5),
                        right: Dimension::Cells(0.5),
                        top: Dimension::Cells(0.25),
                        bottom: Dimension::Cells(0.25),
                    })
                    .border(BoxDimension::new(Dimension::Pixels(1.)))
                    .border_corners(Some(if is_bottom {
                        Corners {
                            top_left: SizedPoly {
                                width: Dimension::Cells(0.),
                                height: Dimension::Cells(0.33),
                                poly: &[],
                            },
                            top_right: SizedPoly {
                                width: Dimension::Cells(0.),
                                height: Dimension::Cells(0.33),
                                poly: &[],
                            },
                            bottom_left: SizedPoly {
                                width: Dimension::Cells(0.5),
                                height: Dimension::Cells(0.5),
                                poly: BOTTOM_LEFT_ROUNDED_CORNER,
                            },
                            bottom_right: SizedPoly {
                                width: Dimension::Cells(0.5),
                                height: Dimension::Cells(0.5),
                                poly: BOTTOM_RIGHT_ROUNDED_CORNER,
                            },
                        }
                    } else {
                        Corners {
                            top_left: SizedPoly {
                                width: Dimension::Cells(0.5),
                                height: Dimension::Cells(0.5),
                                poly: TOP_LEFT_ROUNDED_CORNER,
                            },
                            top_right: SizedPoly {
                                width: Dimension::Cells(0.5),
                                height: Dimension::Cells(0.5),
                                poly: TOP_RIGHT_ROUNDED_CORNER,
                            },
                            bottom_left: SizedPoly {
                                width: Dimension::Cells(0.),
                                height: Dimension::Cells(0.33),
                                poly: &[],
                            },
                            bottom_right: SizedPoly {
                                width: Dimension::Cells(0.),
                                height: Dimension::Cells(0.33),
                                poly: &[],
                            },
                        }
                    }))
                    .colors({
                        let inactive_tab = colors.inactive_tab();
                        let bg = bg_color
                            .unwrap_or_else(|| inactive_tab.bg_color.into())
                            .to_linear();
                        let edge = colors.inactive_tab_edge().to_linear();
                        ElementColors {
                            border: BorderColor {
                                left: bg,
                                right: edge,
                                top: bg,
                                bottom: bg,
                            },
                            bg: bg.into(),
                            text: fg_color
                                .unwrap_or_else(|| inactive_tab.fg_color.into())
                                .to_linear()
                                .into(),
                        }
                    })
                    .hover_colors({
                        let inactive_tab_hover = colors.inactive_tab_hover();
                        Some(ElementColors {
                            border: BorderColor::new(
                                bg_color
                                    .unwrap_or_else(|| inactive_tab_hover.bg_color.into())
                                    .to_linear(),
                            ),
                            bg: bg_color
                                .unwrap_or_else(|| inactive_tab_hover.bg_color.into())
                                .to_linear()
                                .into(),
                            text: fg_color
                                .unwrap_or_else(|| inactive_tab_hover.fg_color.into())
                                .to_linear()
                                .into(),
                        })
                    }),
                TabBarItem::WindowButton(button) => window_button_element(
                    button,
                    self.window_state.contains(window::WindowState::MAXIMIZED),
                    &font,
                    &metrics,
                    tab_bar_height,
                    &self.config,
                ),
            }
        };

        // Reserve space for the native titlebar buttons
        if self
            .config
            .window_decorations
            .contains(::window::WindowDecorations::INTEGRATED_BUTTONS)
            && self.config.integrated_title_button_style == IntegratedTitleButtonStyle::MacOsNative
            && !self.window_state.contains(window::WindowState::FULL_SCREEN)
        {
            left_status.push(
                Element::new(&font, ElementContent::Text("".to_string())).margin(BoxDimension {
                    left: Dimension::Cells(4.0), // FIXME: determine exact width of macos ... buttons
                    right: Dimension::Cells(0.),
                    top: Dimension::Cells(0.),
                    bottom: Dimension::Cells(0.),
                }),
            );
        }

        let mut left_buttons = vec![];
        let mut tab_entries = vec![];
        let mut new_tab_button = None;
        for item in items {
            match item.item {
                TabBarItem::LeftStatus => left_status.push(item_to_elem(item)),
                TabBarItem::None | TabBarItem::RightStatus => right_eles.push(item_to_elem(item)),
                TabBarItem::WindowButton(_) => {
                    if self.config.integrated_title_button_alignment
                        == IntegratedTitleButtonAlignment::Left
                    {
                        left_buttons.push(item_to_elem(item))
                    } else {
                        right_eles.push(item_to_elem(item))
                    }
                }
                TabBarItem::Tab { .. } => tab_entries.push(item),
                TabBarItem::NewTabButton => new_tab_button = Some(item_to_elem(item)),
                TabBarItem::ScrollLeft | TabBarItem::ScrollRight => {}
            }
        }

        let window_buttons_at_left = self
            .config
            .window_decorations
            .contains(window::WindowDecorations::INTEGRATED_BUTTONS)
            && (self.config.integrated_title_button_alignment
                == IntegratedTitleButtonAlignment::Left
                || self.config.integrated_title_button_style
                    == IntegratedTitleButtonStyle::MacOsNative);

        let left_padding = if window_buttons_at_left {
            if self.config.integrated_title_button_style == IntegratedTitleButtonStyle::MacOsNative
            {
                if !self.window_state.contains(window::WindowState::FULL_SCREEN) {
                    Dimension::Pixels(70.0)
                } else {
                    Dimension::Cells(0.5)
                }
            } else {
                Dimension::Pixels(window_buttons_edge_padding(
                    &self.config,
                    &metrics,
                    tab_bar_height,
                ))
            }
        } else {
            // Room for the curve at the base of the first tab, when it's
            // the active one, so that it isn't cut off by the window edge
            Dimension::Pixels(tab_padding.max(flare_radius - gap_left))
        };

        let border = self.get_os_border();
        let layout_context = LayoutContext {
            height: DimensionContext {
                dpi: self.dimensions.dpi as f32,
                pixel_max: self.dimensions.pixel_height as f32,
                pixel_cell: metrics.cell_size.height as f32,
            },
            width: DimensionContext {
                dpi: self.dimensions.dpi as f32,
                pixel_max: self.dimensions.pixel_width as f32,
                pixel_cell: metrics.cell_size.width as f32,
            },
            bounds: euclid::rect(
                border.left.get() as f32,
                0.,
                self.dimensions.pixel_width as f32 - (border.left + border.right).get() as f32,
                tab_bar_height,
            ),
            metrics: &metrics,
            gl_state: self.render_state.as_ref().unwrap(),
            zindex: 10,
        };
        let measure = |element: &Element| -> anyhow::Result<f32> {
            Ok(self
                .compute_element(&layout_context, element)?
                .bounds
                .width())
        };

        let left_status_element = if left_status.is_empty() {
            None
        } else {
            Some(
                Element::new(&font, ElementContent::Children(left_status))
                    .colors(container_colors.clone()),
            )
        };

        // Work out how much room is left over for the tabs, after
        // everything else in the tab bar has been accounted for
        let cell_width = metrics.cell_size.width as f32;
        let mut available = layout_context.bounds.width()
            - left_padding.evaluate_as_pixels(layout_context.width)
            - measure(&Element::new(
                &font,
                ElementContent::Children(right_eles.clone()),
            ))?
            // Leave a little slack so that rounding can never push the
            // right hand side elements onto a new line
            - cell_width;
        if let Some(element) = &left_status_element {
            available -= measure(element)?;
        }
        for element in left_buttons.iter().chain(new_tab_button.iter()) {
            available -= measure(element)?;
        }
        let available = available.max(0.);

        let num_tabs = tab_entries.len();
        let active_tab = tab_entries
            .iter()
            .position(|item| matches!(item.item, TabBarItem::Tab { active: true, .. }));
        let show_close = self.config.show_close_tab_button_in_tabs;
        let close_width = if show_close {
            measure(&make_x_button(&font, &metrics, &colors, 0, false, false))?
        } else {
            0.
        };
        // Everything in the width of a tab's slot besides its title: the
        // horizontal padding (half a cell either side, which the box model
        // rounds down), 1px border, and with connect_active_tab_to_pane,
        // the gap around it. tab_width is the width of a whole slot.
        let tab_chrome = 2. * tab_padding + 2. + tab_gap;

        let fixed_width = self.config.fixed_width_tabs;
        let mut first_visible = 0;
        let mut num_visible = num_tabs;
        let mut overflowing = false;
        let mut tab_width = if fixed_width {
            let max_width =
                self.config.tab_max_width as f32 * cell_width + tab_chrome + close_width;
            let min_width =
                (self.config.tab_min_width as f32 * cell_width + tab_chrome).min(max_width);
            let fit = available / num_tabs.max(1) as f32;
            if fit >= min_width || num_tabs <= 1 {
                fit.min(max_width)
            } else {
                // Not all of the tabs fit: show as many as we can at the
                // minimum width, with arrows to scroll through the rest,
                // and keep the active tab in view
                overflowing = true;
                let arrow_width = measure(&scroll_arrow_element(
                    &font,
                    &metrics,
                    &colors,
                    TabBarItem::ScrollLeft,
                    true,
                ))?;
                let strip = (available - 2. * arrow_width).max(min_width);
                num_visible = ((strip / min_width).floor() as usize).clamp(1, num_tabs);

                first_visible = self.tab_strip.first_visible.get();
                if let Some(active) = active_tab {
                    if self.tab_strip.last_active.get() != Some(active) {
                        if active < first_visible {
                            first_visible = active;
                        } else if active >= first_visible + num_visible {
                            first_visible = active + 1 - num_visible;
                        }
                    }
                }
                first_visible = first_visible.min(num_tabs - num_visible);

                (strip / num_visible as f32).min(max_width)
            }
        } else {
            let num_buttons = num_tabs + new_tab_button.iter().count();
            ((self.dimensions.pixel_width as f32 / num_buttons.max(1) as f32)
                - (1.5 * cell_width)
                - tab_gap)
                .max(0.)
        };
        if fixed_width {
            if let Some(lock) = self.tab_strip.width_lock {
                // The lock was taken from a tab's UI item, which spans its
                // whole slot
                tab_width = tab_width.min(lock);
            }
            // Whole pixels, so that every tab comes out the same width
            tab_width = tab_width.floor();
        }
        self.tab_strip.first_visible.set(first_visible);
        self.tab_strip.last_active.set(active_tab);

        // Like Firefox, once the tabs get narrow, only the active tab and
        // the one under the mouse get a close button
        let roomy = tab_width - tab_chrome - close_width >= 8. * cell_width;

        let mut left_eles = left_buttons;
        let drop_index = self.tab_strip.drop_index;
        if overflowing {
            left_eles.push(scroll_arrow_element(
                &font,
                &metrics,
                &colors,
                TabBarItem::ScrollLeft,
                first_visible > 0,
            ));
        }
        for item in tab_entries.iter().skip(first_visible).take(num_visible) {
            let (tab_idx, active) = match item.item {
                TabBarItem::Tab { tab_idx, active } => (tab_idx, active),
                _ => unreachable!(),
            };
            if drop_index == Some(tab_idx) {
                left_eles.push(drop_marker_element(&font, &colors, tab_vertical_alignment));
            }
            let mut elem = item_to_elem(item);
            let kids = match elem.content {
                ElementContent::Children(kids) => kids,
                ElementContent::Text(_) | ElementContent::Poly { .. } => unreachable!(),
            };
            if fixed_width {
                let with_close =
                    show_close && (active || roomy || self.tab_strip.hovered_tab == Some(tab_idx));
                let title_width =
                    (tab_width - tab_chrome - if with_close { close_width } else { 0. }).max(0.);
                // Transparent rather than inheriting the tab's background:
                // painting a translucent tab color twice would darken it
                let mut content = vec![Element::new(&font, ElementContent::Children(kids))
                    .min_width(Some(Dimension::Pixels(title_width)))
                    .max_width(Some(Dimension::Pixels(title_width)))
                    .colors(ElementColors {
                        border: BorderColor::default(),
                        bg: InheritableColor::Color(window::color::LinearRgba::TRANSPARENT),
                        text: InheritableColor::Inherited,
                    })];
                if with_close {
                    content.push(make_x_button(
                        &font, &metrics, &colors, tab_idx, active, false,
                    ));
                }
                elem.content = ElementContent::Children(content);
            } else {
                let mut kids = kids;
                elem.max_width = Some(Dimension::Pixels(tab_width));
                if show_close {
                    kids.push(make_x_button(
                        &font, &metrics, &colors, tab_idx, active, true,
                    ));
                }
                elem.content = ElementContent::Children(kids);
            }
            left_eles.push(elem);
        }
        // A drop after the last visible tab
        if matches!(drop_index, Some(idx) if idx >= first_visible + num_visible) {
            left_eles.push(drop_marker_element(&font, &colors, tab_vertical_alignment));
        }
        if overflowing {
            left_eles.push(scroll_arrow_element(
                &font,
                &metrics,
                &colors,
                TabBarItem::ScrollRight,
                first_visible + num_visible < num_tabs,
            ));
        }
        left_eles.extend(new_tab_button);

        let mut children = vec![];

        if let Some(element) = left_status_element {
            children.push(element);
        }

        children.push(
            Element::new(&font, ElementContent::Children(left_eles))
                .vertical_align(tab_vertical_alignment)
                .colors(container_colors.clone())
                .padding(BoxDimension {
                    left: left_padding,
                    right: Dimension::Cells(0.),
                    top: Dimension::Cells(0.),
                    bottom: Dimension::Cells(0.),
                })
                .zindex(1),
        );
        children.push(
            Element::new(&font, ElementContent::Children(right_eles))
                .colors(container_colors.clone())
                .padding(BoxDimension {
                    left: Dimension::Cells(0.),
                    right: Dimension::Pixels(if window_buttons_at_left {
                        0.
                    } else {
                        window_buttons_edge_padding(&self.config, &metrics, tab_bar_height)
                    }),
                    top: Dimension::Cells(0.),
                    bottom: Dimension::Cells(0.),
                })
                .float(Float::Right),
        );

        let content = ElementContent::Children(children);

        let tabs = Element::new(&font, content)
            .display(DisplayType::Block)
            .item_type(UIItemType::TabBar(TabBarItem::None))
            .min_width(Some(Dimension::Pixels(self.dimensions.pixel_width as f32)))
            .min_height(Some(Dimension::Pixels(tab_bar_height)))
            .vertical_align(tab_vertical_alignment)
            .colors(container_colors);

        let mut computed = self.compute_element(&layout_context, &tabs)?;

        if let Some((dragged_idx, left)) = self.dragged_tab_position() {
            apply_tab_drag(&mut computed, dragged_idx, left);
        }

        if connected {
            let radius = corner_size.evaluate_as_pixels(layout_context.width);
            self.paint_tab_bar_around_active_tab(
                &mut computed,
                &layout_context,
                &font,
                radius,
                flare_radius,
                bar_bg,
                pane_bg,
                tab_highlight(palette, bar_bg_srgb),
            )?;
        }

        computed.translate(euclid::vec2(
            0.,
            if self.config.tab_bar_at_bottom {
                self.dimensions.pixel_height as f32
                    - (computed.bounds.height() + border.bottom.get() as f32)
            } else {
                border.top.get() as f32
            },
        ));

        Ok(computed)
    }

    pub fn paint_fancy_tab_bar(&self) -> anyhow::Result<Vec<UIItem>> {
        let computed = self.fancy_tab_bar.as_ref().ok_or_else(|| {
            anyhow::anyhow!("paint_fancy_tab_bar called but fancy_tab_bar is None")
        })?;
        let ui_items = computed.ui_items();

        let gl_state = self.render_state.as_ref().unwrap();
        self.render_element(&computed, gl_state, None)?;

        Ok(ui_items)
    }
}

fn make_x_button(
    font: &Rc<LoadedFont>,
    metrics: &RenderMetrics,
    colors: &TabBarColors,
    tab_idx: usize,
    active: bool,
    float_right: bool,
) -> Element {
    // A circle around the cross, like a browser's: the hover background
    // fills it, and the 1px border, in the same color, rounds it off
    let cell_height = metrics.cell_size.height as f32;
    // Even, so that the circle's radius is a whole number of pixels and
    // its four corners meet without a seam
    let glyph = (cell_height * 0.2).round() * 2.;
    let pad = (cell_height * 0.2).round();
    let radius = Dimension::Pixels((glyph + 2. * pad + 2.) / 2.);
    let corner = |poly| SizedPoly {
        width: radius,
        height: radius,
        poly,
    };
    let clear = window::color::LinearRgba::TRANSPARENT;
    Element::new(
        &font,
        ElementContent::Poly {
            line_width: metrics.underline_height.max(2),
            poly: SizedPoly {
                poly: X_BUTTON,
                width: Dimension::Pixels(glyph),
                height: Dimension::Pixels(glyph),
            },
        },
    )
    .border(BoxDimension::new(Dimension::Pixels(1.)))
    .border_corners(Some(Corners {
        top_left: corner(TOP_LEFT_ROUNDED_CORNER),
        top_right: corner(TOP_RIGHT_ROUNDED_CORNER),
        bottom_left: corner(BOTTOM_LEFT_ROUNDED_CORNER),
        bottom_right: corner(BOTTOM_RIGHT_ROUNDED_CORNER),
    }))
    // Ensure that we draw our background over the
    // top of the rest of the tab contents
    .zindex(1)
    .vertical_align(VerticalAlign::Middle)
    .float(if float_right {
        Float::Right
    } else {
        Float::None
    })
    .item_type(UIItemType::CloseTab(tab_idx))
    .colors(ElementColors {
        border: BorderColor::new(clear),
        // When floating over the title it needs the tab's background to
        // hide the title beneath it; otherwise it has a transparent one
        bg: if float_right {
            InheritableColor::Inherited
        } else {
            InheritableColor::Color(clear)
        },
        text: InheritableColor::Inherited,
    })
    .hover_colors({
        let inactive_tab_hover = colors.inactive_tab_hover();
        let active_tab = colors.active_tab();

        let bg = (if active {
            inactive_tab_hover.bg_color
        } else {
            active_tab.bg_color
        })
        .to_linear();
        Some(ElementColors {
            border: BorderColor::new(bg),
            bg: bg.into(),
            text: (if active {
                inactive_tab_hover.fg_color
            } else {
                active_tab.fg_color
            })
            .to_linear()
            .into(),
        })
    })
    .padding(BoxDimension::new(Dimension::Pixels(pad)))
    .margin(BoxDimension {
        left: Dimension::Cells(0.5),
        right: Dimension::Cells(0.),
        top: Dimension::Cells(0.),
        bottom: Dimension::Cells(0.),
    })
}

/// The arrows shown at either end of the tabs when they overflow
fn scroll_arrow_element(
    font: &Rc<LoadedFont>,
    metrics: &RenderMetrics,
    colors: &TabBarColors,
    item: TabBarItem,
    enabled: bool,
) -> Element {
    let new_tab = colors.new_tab();
    let new_tab_hover = colors.new_tab_hover();
    let text = if enabled {
        new_tab.fg_color.to_linear()
    } else {
        new_tab.fg_color.to_linear().mul_alpha(0.35)
    };
    Element::new(
        font,
        ElementContent::Poly {
            line_width: metrics.underline_height.max(2),
            poly: SizedPoly {
                poly: if item == TabBarItem::ScrollLeft {
                    LEFT_CHEVRON
                } else {
                    RIGHT_CHEVRON
                },
                width: Dimension::Pixels(metrics.cell_size.height as f32 / 2.),
                height: Dimension::Pixels(metrics.cell_size.height as f32 / 2.),
            },
        },
    )
    .vertical_align(VerticalAlign::Middle)
    .item_type(UIItemType::TabBar(item))
    .margin(BoxDimension {
        left: Dimension::Cells(0.25),
        right: Dimension::Cells(0.25),
        top: Dimension::Cells(0.2),
        bottom: Dimension::Cells(0.),
    })
    .padding(BoxDimension {
        left: Dimension::Cells(0.25),
        right: Dimension::Cells(0.25),
        top: Dimension::Cells(0.2),
        bottom: Dimension::Cells(0.25),
    })
    .border(BoxDimension::new(Dimension::Pixels(1.)))
    .colors(ElementColors {
        border: BorderColor::default(),
        bg: new_tab.bg_color.to_linear().into(),
        text: text.into(),
    })
    .hover_colors(enabled.then(|| ElementColors {
        border: BorderColor::default(),
        bg: new_tab_hover.bg_color.to_linear().into(),
        text: new_tab_hover.fg_color.to_linear().into(),
    }))
}

fn tab_index_of(element: &ComputedElement) -> Option<usize> {
    match element.item_type {
        Some(UIItemType::TabBar(TabBarItem::Tab { tab_idx, .. })) => Some(tab_idx),
        _ => None,
    }
}

/// Visit each tab element in the computed tab bar
fn for_each_tab(element: &mut ComputedElement, f: &mut impl FnMut(&mut ComputedElement, usize)) {
    if let Some(tab_idx) = tab_index_of(element) {
        f(element, tab_idx);
        return;
    }
    if let ComputedElementContent::Children(kids) = &mut element.content {
        for kid in kids {
            for_each_tab(kid, f);
        }
    }
}

fn raise_zindex(element: &mut ComputedElement, delta: i8) {
    element.zindex = element.zindex.saturating_add(delta);
    if let ComputedElementContent::Children(kids) = &mut element.content {
        for kid in kids {
            raise_zindex(kid, delta);
        }
    }
}

/// Move the tab being dragged so that it follows the pointer (keeping it
/// within the tab strip), draw it above its neighbours, and stop the
/// tabs it passes over from showing a hover highlight
fn apply_tab_drag(computed: &mut ComputedElement, dragged_idx: usize, left: f32) {
    let mut strip_min = f32::MAX;
    let mut strip_max = f32::MIN;
    let mut dragged_width = None;
    for_each_tab(computed, &mut |tab, tab_idx| {
        strip_min = strip_min.min(tab.bounds.min_x());
        strip_max = strip_max.max(tab.bounds.max_x());
        if tab_idx == dragged_idx {
            dragged_width.replace(tab.bounds.width());
        }
    });
    let dragged_width = match dragged_width {
        Some(w) => w,
        None => return,
    };
    let left = left.min(strip_max - dragged_width).max(strip_min);

    for_each_tab(computed, &mut |tab, tab_idx| {
        if tab_idx == dragged_idx {
            let delta = left - tab.bounds.min_x();
            tab.translate(euclid::vec2(delta, 0.));
            raise_zindex(tab, 2);
        } else {
            tab.hover_colors = None;
        }
    });
}

/// Marks where a tab being dragged over the tab bar would be dropped
fn drop_marker_element(
    font: &Rc<LoadedFont>,
    colors: &TabBarColors,
    vertical_align: VerticalAlign,
) -> Element {
    let marker = colors.active_tab().fg_color.to_linear();
    Element::new(font, ElementContent::Text(String::new()))
        .vertical_align(vertical_align)
        .min_width(Some(Dimension::Pixels(3.)))
        .min_height(Some(Dimension::Cells(1.25)))
        .margin(BoxDimension {
            left: Dimension::Pixels(1.),
            right: Dimension::Pixels(1.),
            top: Dimension::Cells(0.2),
            bottom: Dimension::Cells(0.2),
        })
        .colors(ElementColors {
            border: BorderColor::default(),
            bg: marker.into(),
            text: marker.into(),
        })
}

impl crate::TermWindow {
    /// With connect_active_tab_to_pane, paint the tab bar's background
    /// everywhere except for the active tab and the curves at its base,
    /// and fill those with `pane_bg`, so that the active tab looks like part
    /// of the pane. The tab bar's background is never painted under the
    /// pane colored areas: with a translucent window, painting the pane's
    /// color over the tab bar's would make the active tab darker than the
    /// pane.
    ///
    /// The rounded corners are made by painting curved pieces of the
    /// (normally opaque) tab bar background over square pane colored areas,
    /// so that there's only one antialiased edge along each curve, and no
    /// seam where two would meet.
    fn paint_tab_bar_around_active_tab(
        &self,
        computed: &mut ComputedElement,
        layout_context: &LayoutContext,
        font: &Rc<LoadedFont>,
        radius: f32,
        flare_radius: f32,
        bar_bg: window::color::LinearRgba,
        pane_bg: window::color::LinearRgba,
        highlight: window::color::LinearRgba,
    ) -> anyhow::Result<()> {
        let bar = computed.bounds;
        // The background, and the curves that join the active tab to the
        // pane, go on a layer beneath the tabs: those curves reach out past
        // the sides of the active tab, and a neighboring tab's hover
        // background must draw over them, not be cut into by them
        let zindex = computed.zindex.saturating_sub(1);
        let mut below = vec![];

        let mut rect = |x0: f32, y0: f32, x1: f32, y1: f32, color| {
            let (x0, x1) = (x0.max(bar.min_x()), x1.min(bar.max_x()));
            let (y0, y1) = (y0.max(bar.min_y()), y1.min(bar.max_y()));
            if x1 > x0 && y1 > y0 {
                below.push(filled_rect(
                    euclid::rect(x0, y0, x1 - x0, y1 - y0),
                    color,
                    zindex,
                ));
            }
        };

        let active = find_active_tab(computed).map(|tab| (tab.border_rect, tab.zindex));
        // Curved pieces: position, size, shape, color, and the layer they
        // go on
        let mut curves: Vec<(
            f32,
            f32,
            f32,
            &'static [Poly],
            window::color::LinearRgba,
            CurveLayer,
        )> = vec![];
        let mut above = vec![];
        let mut mask_zindex = zindex;
        match active {
            None => rect(bar.min_x(), bar.min_y(), bar.max_x(), bar.max_y(), bar_bg),
            Some((tab, tab_zindex)) => {
                // Above the tab, so that its corners get rounded off
                mask_zindex = tab_zindex.saturating_add(1);
                // r rounds off the tab's own corners, and f is the radius
                // of the curves that join its base to the pane, which
                // mustn't be taller than the tab's side
                let r = radius;
                let f = flare_radius.min(tab.height() - r).max(0.);
                let (x0, x1) = (tab.min_x(), tab.max_x());
                // Either side of the tab and its curves
                rect(bar.min_x(), bar.min_y(), x0 - f, bar.max_y(), bar_bg);
                rect(x1 + f, bar.min_y(), bar.max_x(), bar.max_y(), bar_bg);

                // A faint highlight along the tab's outer edge, fading out
                // down its sides, as if light is catching its rim
                let mut edge = |x: f32, y: f32, w: f32, h: f32, alpha: f32| {
                    if w > 0. && h > 0. {
                        let mut piece = filled_rect(
                            euclid::rect(x, y, w, h),
                            highlight.mul_alpha(alpha),
                            mask_zindex.saturating_add(1),
                        );
                        piece.zindex = mask_zindex.saturating_add(1);
                        above.push(piece);
                    }
                };
                const FADE_STEPS: usize = 8;

                if self.config.tab_bar_at_bottom {
                    // The tab hangs from the top of the tab bar, joining
                    // the pane above it
                    let (y0, y1) = (bar.min_y(), tab.max_y());
                    rect(x0 - f, y1, x1 + f, bar.max_y(), bar_bg);
                    rect(x0 - f, y0 + f, x0, y1, bar_bg);
                    rect(x1, y0 + f, x1 + f, y1, bar_bg);
                    // Extend the tab to the edge of the tab bar
                    rect(x0, y0, x1, tab.min_y(), pane_bg);
                    // Under the curves
                    rect(x0 - f, y0, x0, y0 + f, pane_bg);
                    rect(x1, y0, x1 + f, y0 + f, pane_bg);
                    curves.extend([
                        (
                            x0 - f,
                            y0,
                            f,
                            TOP_RIGHT_ROUNDED_CORNER,
                            bar_bg,
                            CurveLayer::Under,
                        ),
                        (
                            x1,
                            y0,
                            f,
                            TOP_LEFT_ROUNDED_CORNER,
                            bar_bg,
                            CurveLayer::Under,
                        ),
                        (
                            x0,
                            y1 - r,
                            r,
                            SQUARE_MINUS_TOP_RIGHT_DISC,
                            bar_bg,
                            CurveLayer::Mask,
                        ),
                        (
                            x1 - r,
                            y1 - r,
                            r,
                            SQUARE_MINUS_TOP_LEFT_DISC,
                            bar_bg,
                            CurveLayer::Mask,
                        ),
                        (
                            x0,
                            y1 - r,
                            r,
                            rim_ring(RimCorner::BottomLeft, r),
                            highlight,
                            CurveLayer::OnTop,
                        ),
                        (
                            x1 - r,
                            y1 - r,
                            r,
                            rim_ring(RimCorner::BottomRight, r),
                            highlight,
                            CurveLayer::OnTop,
                        ),
                    ]);
                    edge(x0 + r, y1 - 1., x1 - x0 - 2. * r, 1., 1.);
                    let fade = (y1 - y0 - r) * 0.6 / FADE_STEPS as f32;
                    for step in 0..FADE_STEPS {
                        let alpha = 1. - (step as f32 + 0.5) / FADE_STEPS as f32;
                        let y = y1 - r - fade * (step + 1) as f32;
                        edge(x0, y, 1., fade, alpha);
                        edge(x1 - 1., y, 1., fade, alpha);
                    }
                } else {
                    let (y0, y1) = (tab.min_y(), bar.max_y());
                    rect(x0 - f, bar.min_y(), x1 + f, y0, bar_bg);
                    rect(x0 - f, y0, x0, y1 - f, bar_bg);
                    rect(x1, y0, x1 + f, y1 - f, bar_bg);
                    rect(x0, tab.max_y(), x1, y1, pane_bg);
                    rect(x0 - f, y1 - f, x0, y1, pane_bg);
                    rect(x1, y1 - f, x1 + f, y1, pane_bg);
                    curves.extend([
                        (
                            x0 - f,
                            y1 - f,
                            f,
                            BOTTOM_RIGHT_ROUNDED_CORNER,
                            bar_bg,
                            CurveLayer::Under,
                        ),
                        (
                            x1,
                            y1 - f,
                            f,
                            BOTTOM_LEFT_ROUNDED_CORNER,
                            bar_bg,
                            CurveLayer::Under,
                        ),
                        (
                            x0,
                            y0,
                            r,
                            SQUARE_MINUS_BOTTOM_RIGHT_DISC,
                            bar_bg,
                            CurveLayer::Mask,
                        ),
                        (
                            x1 - r,
                            y0,
                            r,
                            SQUARE_MINUS_BOTTOM_LEFT_DISC,
                            bar_bg,
                            CurveLayer::Mask,
                        ),
                        (
                            x0,
                            y0,
                            r,
                            rim_ring(RimCorner::TopLeft, r),
                            highlight,
                            CurveLayer::OnTop,
                        ),
                        (
                            x1 - r,
                            y0,
                            r,
                            rim_ring(RimCorner::TopRight, r),
                            highlight,
                            CurveLayer::OnTop,
                        ),
                    ]);
                    edge(x0 + r, y0, x1 - x0 - 2. * r, 1., 1.);
                    let fade = (y1 - y0 - r) * 0.6 / FADE_STEPS as f32;
                    for step in 0..FADE_STEPS {
                        let alpha = 1. - (step as f32 + 0.5) / FADE_STEPS as f32;
                        let y = y0 + r + fade * step as f32;
                        edge(x0, y, 1., fade, alpha);
                        edge(x1 - 1., y, 1., fade, alpha);
                    }
                }
            }
        }

        let mut under = vec![];
        for (x, y, size, poly, color, layer) in curves {
            let element = Element::new(
                font,
                ElementContent::Poly {
                    line_width: 1,
                    poly: SizedPoly {
                        poly,
                        width: Dimension::Pixels(size),
                        height: Dimension::Pixels(size),
                    },
                },
            )
            .colors(ElementColors {
                border: BorderColor::default(),
                bg: InheritableColor::Color(window::color::LinearRgba::TRANSPARENT),
                text: color.into(),
            });
            let mut piece = self.compute_element(layout_context, &element)?;
            piece.translate(euclid::vec2(
                x - piece.bounds.min_x(),
                y - piece.bounds.min_y(),
            ));
            match layer {
                CurveLayer::Under => {
                    // Drawn after the background rectangles on the same
                    // layer, so over them
                    piece.zindex = zindex;
                    under.push(piece);
                }
                CurveLayer::Mask => {
                    piece.zindex = mask_zindex;
                    above.push(piece);
                }
                CurveLayer::OnTop => {
                    piece.zindex = mask_zindex.saturating_add(1);
                    above.push(piece);
                }
            }
        }
        // Keep the highlight above the curves that round the tab off
        above.sort_by_key(|piece| piece.zindex);

        if let ComputedElementContent::Children(kids) = &mut computed.content {
            // The background goes ahead of everything else, so that the
            // tabs draw over it, and the curves after it
            below.extend(under);
            kids.splice(0..0, below);
            kids.extend(above);
        }
        Ok(())
    }
}

/// Where a curved piece painted by paint_tab_bar_around_active_tab goes
#[derive(Clone, Copy)]
enum CurveLayer {
    /// Beneath the tabs, with the tab bar's background
    Under,
    /// Over the active tab, to round off its corners
    Mask,
    /// Over the masks
    OnTop,
}

fn find_active_tab(element: &ComputedElement) -> Option<&ComputedElement> {
    if matches!(
        element.item_type,
        Some(UIItemType::TabBar(TabBarItem::Tab { active: true, .. }))
    ) {
        return Some(element);
    }
    match &element.content {
        ComputedElementContent::Children(kids) => kids.iter().find_map(find_active_tab),
        _ => None,
    }
}

/// A plain rectangle filled with `color`
fn filled_rect(
    rect: window::RectF,
    color: window::color::LinearRgba,
    zindex: i8,
) -> ComputedElement {
    ComputedElement {
        item_type: None,
        zindex,
        bounds: rect,
        border_rect: rect,
        border: PixelDimension::default(),
        border_corners: None,
        colors: ElementColors {
            border: BorderColor::default(),
            bg: color.into(),
            text: color.into(),
        },
        hover_colors: None,
        padding: rect,
        content_rect: rect,
        baseline: 0.,
        content: ComputedElementContent::Children(vec![]),
    }
}

/// The colors used by the fancy tab bar
pub struct FancyTabBarColors {
    pub tabs: TabBarColors,
    /// The background and text color of the tab bar itself
    pub bar_bg: SrgbaTuple,
    pub bar_fg: SrgbaTuple,
}

/// Mix `a` with `amount` of `b`
fn mix(a: SrgbaTuple, b: SrgbaTuple, amount: f32) -> SrgbaTuple {
    SrgbaTuple(
        a.0 + (b.0 - a.0) * amount,
        a.1 + (b.1 - a.1) * amount,
        a.2 + (b.2 - a.2) * amount,
        1.0,
    )
}

fn is_dark(color: SrgbaTuple) -> bool {
    0.2126 * color.0 + 0.7152 * color.1 + 0.0722 * color.2 < 0.5
}

impl crate::TermWindow {
    /// The fancy tab bar's colors. With connect_active_tab_to_pane, any
    /// that haven't been configured, in `colors.tab_bar` or as the
    /// `window_frame` titlebar colors, are derived from the terminal's
    /// colors, so that the tab bar matches the color scheme: the tab bar is
    /// a shade darker than the terminal background (or for light schemes,
    /// a little darker still), and inactive tab titles are dimmed.
    pub fn fancy_tab_bar_colors(&self, palette: &ColorPalette) -> FancyTabBarColors {
        let configured = self
            .config
            .colors
            .as_ref()
            .and_then(|c| c.tab_bar.as_ref())
            .cloned()
            .unwrap_or_default();
        let frame = &self.config.window_frame;
        let focused = self.focused.is_some();
        let configured_bar_bg: SrgbaTuple = if focused {
            frame.active_titlebar_bg
        } else {
            frame.inactive_titlebar_bg
        }
        .into();
        let configured_bar_fg: SrgbaTuple = if focused {
            frame.active_titlebar_fg
        } else {
            frame.inactive_titlebar_fg
        }
        .into();

        if !self.config.connect_active_tab_to_pane {
            return FancyTabBarColors {
                tabs: configured,
                bar_bg: configured_bar_bg,
                bar_fg: configured_bar_fg,
            };
        }

        let bg = palette.background;
        let fg = palette.foreground;
        let black = SrgbaTuple(0., 0., 0., 1.);
        let bar_bg = if !frame.titlebar_bg_is_default() {
            configured_bar_bg
        } else if is_dark(bg) {
            mix(bg, black, 0.4)
        } else {
            mix(bg, black, 0.1)
        };
        let bar_fg = if !frame.titlebar_fg_is_default() {
            configured_bar_fg
        } else {
            mix(fg, bar_bg, 0.2)
        };

        let tab = |bg_color: SrgbaTuple, fg_color: SrgbaTuple| config::TabBarColor {
            bg_color: bg_color.into(),
            fg_color: fg_color.into(),
            ..Default::default()
        };
        let dim = mix(fg, bar_bg, 0.45);
        let hover_bg = mix(bar_bg, fg, 0.09);

        FancyTabBarColors {
            tabs: TabBarColors {
                background: configured.background.or(Some(bar_bg.into())),
                active_tab: configured.active_tab.or(Some(tab(bg, fg))),
                inactive_tab: configured.inactive_tab.or(Some(tab(bar_bg, dim))),
                inactive_tab_hover: configured.inactive_tab_hover.or(Some(tab(hover_bg, fg))),
                new_tab: configured.new_tab.or(Some(tab(bar_bg, dim))),
                new_tab_hover: configured.new_tab_hover.or(Some(tab(hover_bg, fg))),
                inactive_tab_edge: configured
                    .inactive_tab_edge
                    .or(Some(mix(bar_bg, fg, 0.06).into())),
                inactive_tab_edge_hover: configured.inactive_tab_edge_hover,
            },
            bar_bg,
            bar_fg,
        }
    }
}

/// The color of the faint rim along the active tab's edge: the terminal
/// background lifted towards the text color for dark color schemes, so that
/// it is a little lighter than the tab, or darkened for light ones, where a
/// highlight wouldn't show. It's opaque because the curves at the corners
/// are drawn as shapes, which ignore transparency.
fn tab_highlight(palette: &ColorPalette, bar_bg: SrgbaTuple) -> window::color::LinearRgba {
    if is_dark(palette.background) {
        mix(palette.background, palette.foreground, 0.25).to_linear()
    } else {
        mix(bar_bg, SrgbaTuple(0., 0., 0., 1.), 0.15).to_linear()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum RimCorner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// The rim around one of the active tab's rounded corners: a 1px wide
/// quarter ring in a `radius` sized square, whose outer edge is the same
/// curve as the SQUARE_MINUS_*_DISC shape that rounds the corner off, and
/// whose ends meet the straight 1px edges either side of it. It's filled
/// rather than stroked, so that its edges line up exactly with those.
fn rim_ring(corner: RimCorner, radius: f32) -> &'static [Poly] {
    use std::cell::RefCell;
    use std::collections::HashMap;
    thread_local! {
        static CACHE: RefCell<HashMap<(RimCorner, i8), &'static [Poly]>> =
            RefCell::new(HashMap::new());
    }
    let r = (radius.round() as i64).clamp(2, 127) as i8;
    CACHE.with(|cache| {
        *cache.borrow_mut().entry((corner, r)).or_insert_with(|| {
            use BlockCoord::{Frac, One, Zero};
            // One pixel in, from either edge
            let d = Frac(1, r);
            let nd = Frac(r - 1, r);
            let path: Vec<PolyCommand> = match corner {
                RimCorner::TopLeft => vec![
                    PolyCommand::MoveTo(Zero, One),
                    PolyCommand::QuadTo {
                        control: (Zero, Zero),
                        to: (One, Zero),
                    },
                    PolyCommand::LineTo(One, d),
                    PolyCommand::QuadTo {
                        control: (d, d),
                        to: (d, One),
                    },
                    PolyCommand::LineTo(Zero, One),
                ],
                RimCorner::TopRight => vec![
                    PolyCommand::MoveTo(Zero, Zero),
                    PolyCommand::QuadTo {
                        control: (One, Zero),
                        to: (One, One),
                    },
                    PolyCommand::LineTo(nd, One),
                    PolyCommand::QuadTo {
                        control: (nd, d),
                        to: (Zero, d),
                    },
                    PolyCommand::LineTo(Zero, Zero),
                ],
                RimCorner::BottomLeft => vec![
                    PolyCommand::MoveTo(Zero, Zero),
                    PolyCommand::QuadTo {
                        control: (Zero, One),
                        to: (One, One),
                    },
                    PolyCommand::LineTo(One, nd),
                    PolyCommand::QuadTo {
                        control: (d, nd),
                        to: (d, Zero),
                    },
                    PolyCommand::LineTo(Zero, Zero),
                ],
                RimCorner::BottomRight => vec![
                    PolyCommand::MoveTo(One, Zero),
                    PolyCommand::QuadTo {
                        control: (One, One),
                        to: (Zero, One),
                    },
                    PolyCommand::LineTo(Zero, nd),
                    PolyCommand::QuadTo {
                        control: (nd, nd),
                        to: (nd, Zero),
                    },
                    PolyCommand::LineTo(One, Zero),
                ],
            };
            // Leaked once per corner and radius, as Poly needs 'static data
            let path: &'static [PolyCommand] = Box::leak(path.into_boxed_slice());
            Box::leak(Box::new([Poly {
                path,
                intensity: BlockAlpha::Full,
                style: PolyStyle::Fill,
            }]))
        })
    })
}
