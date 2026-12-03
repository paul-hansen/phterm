use crate::customglyph::*;
use crate::tabbar::{TabBarItem, TabEntry};
use crate::termwindow::box_model::*;
use crate::termwindow::render::corners::*;

use crate::termwindow::render::window_buttons::window_button_element;
use crate::termwindow::{UIItem, UIItemType};
use crate::utilsprites::RenderMetrics;
use config::{Dimension, DimensionContext, TabBarColors};
use std::rc::Rc;
use wezterm_font::LoadedFont;
use wezterm_term::color::{ColorAttribute, ColorPalette};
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
        let colors = self
            .config
            .colors
            .as_ref()
            .and_then(|c| c.tab_bar.as_ref())
            .cloned()
            .unwrap_or_else(TabBarColors::default);

        let mut left_status = vec![];
        let mut right_eles = vec![];
        let bar_colors = ElementColors {
            border: BorderColor::default(),
            bg: if self.focused.is_some() {
                self.config.window_frame.active_titlebar_bg
            } else {
                self.config.window_frame.inactive_titlebar_bg
            }
            .to_linear()
            .into(),
            text: if self.focused.is_some() {
                self.config.window_frame.active_titlebar_fg
            } else {
                self.config.window_frame.inactive_titlebar_fg
            }
            .to_linear()
            .into(),
        };
        let tab_vertical_alignment = if self.config.tab_bar_at_bottom {
            VerticalAlign::Top
        } else {
            VerticalAlign::Bottom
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
                Dimension::Pixels(0.0)
            }
        } else {
            Dimension::Cells(0.5)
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
                    .colors(bar_colors.clone()),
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
        // The horizontal padding (half a cell either side, which the box
        // model rounds down) and 1px border of a tab
        let tab_chrome = 2. * (cell_width * 0.5).floor() + 2.;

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
            ((self.dimensions.pixel_width as f32 / num_buttons.max(1) as f32) - (1.5 * cell_width))
                .max(0.)
        };
        if fixed_width {
            if let Some(lock) = self.tab_strip.width_lock {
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
                let mut content = vec![Element::new(&font, ElementContent::Children(kids))
                    .min_width(Some(Dimension::Pixels(title_width)))
                    .max_width(Some(Dimension::Pixels(title_width)))];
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
                .colors(bar_colors.clone())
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
                .colors(bar_colors.clone())
                .float(Float::Right),
        );

        let content = ElementContent::Children(children);

        let tabs = Element::new(&font, content)
            .display(DisplayType::Block)
            .item_type(UIItemType::TabBar(TabBarItem::None))
            .min_width(Some(Dimension::Pixels(self.dimensions.pixel_width as f32)))
            .min_height(Some(Dimension::Pixels(tab_bar_height)))
            .vertical_align(tab_vertical_alignment)
            .colors(bar_colors);

        let mut computed = self.compute_element(&layout_context, &tabs)?;

        if let Some((dragged_idx, left)) = self.dragged_tab_position() {
            apply_tab_drag(&mut computed, dragged_idx, left);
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
    Element::new(
        &font,
        ElementContent::Poly {
            line_width: metrics.underline_height.max(2),
            poly: SizedPoly {
                poly: X_BUTTON,
                width: Dimension::Pixels(metrics.cell_size.height as f32 / 2.),
                height: Dimension::Pixels(metrics.cell_size.height as f32 / 2.),
            },
        },
    )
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
    .hover_colors({
        let inactive_tab_hover = colors.inactive_tab_hover();
        let active_tab = colors.active_tab();

        Some(ElementColors {
            border: BorderColor::default(),
            bg: (if active {
                inactive_tab_hover.bg_color
            } else {
                active_tab.bg_color
            })
            .to_linear()
            .into(),
            text: (if active {
                inactive_tab_hover.fg_color
            } else {
                active_tab.fg_color
            })
            .to_linear()
            .into(),
        })
    })
    .padding(BoxDimension {
        left: Dimension::Cells(0.25),
        right: Dimension::Cells(0.25),
        top: Dimension::Cells(0.25),
        bottom: Dimension::Cells(0.25),
    })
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
