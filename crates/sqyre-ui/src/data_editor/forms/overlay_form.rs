//! Overlay button form body.
//!
//! Split out of `draw_form`; see `forms.rs` for the tab dispatch.

use super::super::DataEditor;
use super::*;
use crate::widgets::FieldLabel;

impl DataEditor {
    pub(super) fn draw_overlay_form(
        &mut self,
        ui: &mut egui::Ui,
        paint: &mut CatalogPaint<'_>,
        ctx: FormCtx<'_>,
    ) -> bool {
        let catalog = paint.catalog;
        let CatalogPaint {
            icons, previews, ..
        } = paint;
        let FormCtx { macros, .. } = ctx;
        if self.nav.selected_program.is_none() || self.nav.selected_entity.is_none() {
            return false;
        }
        let hub = self.selected_is_quick_access_hub();
        let icon = crate::icons::overlay::resolve(&self.drafts.overlay.icon);
        let field_name = if hub { "Brand" } else { icon.label };
        crate::layout::pair_labeled(ui, egui_phosphor::regular::SMILEY, field_name, |ui| {
            let mut preview_cfg = OverlayButtonConfig::new("preview", "");
            self.drafts.overlay.apply_style_to_config(&mut preview_cfg);
            if hub {
                sqyre_persist::repair_quick_access_hub(&mut preview_cfg);
            }
            let style = crate::icons::overlay::OverlayPaintStyle::from_config(&preview_cfg);
            let preview = crate::icons::overlay::style_preview_button(ui, icon, 48.0, &style)
                .on_hover_text(if hub {
                    help::DE_OVERLAY_HUB
                } else {
                    help::DE_OVERLAY_ICON
                });
            if !hub && preview.clicked() {
                if let Some(id) = self.selected_overlay_button_id() {
                    self.prompts.open_overlay_icon_picker(id);
                }
            }
        });
        if hub {
            help::tip(
                ui.label(sqyre_domain::QUICK_ACCESS_HUB_NAME),
                help::DE_OVERLAY_HUB,
            );
            ui.weak("Drag on screen to move; snaps to a screen edge.");
        } else {
            // One button per macro per program: offer this button's macro and
            // the macros with no button here yet.
            let buttons = self
                .nav
                .selected_program
                .as_deref()
                .and_then(|p| catalog.get(p))
                .map(|p| &p.overlay_buttons);
            let current = self.nav.selected_entity.as_deref();
            let macro_names: Vec<String> = macros
                .iter()
                .filter(|m| {
                    current == Some(m.name.as_str())
                        || !buttons.is_some_and(|b| b.contains_key(&m.name))
                })
                .map(|m| m.name.clone())
                .collect();
            let _ = crate::widgets::labeled_searchable_combo(
                ui,
                FieldLabel::new(crate::icons::MACRO, "Macro", help::DE_OVERLAY_MACRO),
                "overlay_form_macro",
                &mut self.drafts.overlay.macro_name,
                crate::widgets::SearchableComboOpts {
                    options: &macro_names,
                    empty_text: "(pick macro)",
                    none_label: Some(sqyre_domain::EMPTY_NONE),
                    width: Some(220.0),
                    on_option_hover: None,
                    option_icon: None,
                    closed_icon: true,
                    option_label: None,
                },
                None,
            );
        }
        if !hub {
            use sqyre_domain::CoordKind;
            use sqyre_domain::CoordinateRef;
            let point_val = self.drafts.overlay.point.clone();
            let point = CoordinateRef(point_val.clone());
            let display = if point.is_empty() {
                "(unset — use X/Y below)"
            } else {
                point.as_str()
            };
            let clear_tip = (!point_val.is_empty())
                .then_some("Clear — use manual X/Y instead of a catalog point");
            if crate::pickers::coord_ref_field(
                ui,
                catalog,
                icons,
                &mut self.prompts.window_picker,
                crate::pickers::CoordRefFieldOpts {
                    kind: CoordKind::Point,
                    value: &point_val,
                    icon: crate::icons::POINT,
                    pick_tip: "Pick point…",
                    display,
                    program: point.program(),
                    color: None,
                    truncate: false,
                    clear_tip,
                },
                |ui, resp| {
                    if !point.is_empty() {
                        previews.show_for_coordinate_ref(
                            ui,
                            resp,
                            catalog,
                            &point,
                            CoordKind::Point,
                            help::DE_OVERLAY_POINT,
                        );
                    } else {
                        help::tip(resp.clone(), help::DE_OVERLAY_POINT);
                    }
                },
            ) {
                self.drafts.overlay.point.clear();
            }
        }
        let point_set = !hub && !self.drafts.overlay.point.trim().is_empty();
        ui.add_enabled_ui(!point_set, |ui| {
            crate::layout::wrapped_row(ui, |ui| {
                crate::widgets::drag_field(
                    ui,
                    FieldLabel::new(
                        egui_phosphor::regular::ARROWS_HORIZONTAL,
                        "X",
                        if hub {
                            help::DE_OVERLAY_HUB
                        } else {
                            help::DE_OVERLAY_X
                        },
                    ),
                    &mut self.drafts.overlay.x,
                    |d| d.speed(1.0).suffix(" px"),
                );
                crate::widgets::drag_field(
                    ui,
                    FieldLabel::new(
                        egui_phosphor::regular::ARROWS_VERTICAL,
                        "Y",
                        if hub {
                            help::DE_OVERLAY_HUB
                        } else {
                            help::DE_OVERLAY_Y
                        },
                    ),
                    &mut self.drafts.overlay.y,
                    |d| d.speed(1.0).suffix(" px"),
                );
            });
        });
        if point_set {
            let mut loc = OverlayButtonConfig::new("preview", "");
            loc.point = self.drafts.overlay.point.clone();
            loc.x = self.drafts.overlay.x;
            loc.y = self.drafts.overlay.y;
            let (rx, ry) = catalog.resolve_overlay_xy(&loc.point, (loc.x, loc.y));
            ui.weak(format!("Position from point → ({rx:.0}, {ry:.0})"));
        }
        if hub {
            crate::widgets::drag_field(
                ui,
                FieldLabel::new(
                    egui_phosphor::regular::RULER,
                    "Size",
                    help::DE_OVERLAY_HUB_SIZE,
                ),
                &mut self.drafts.overlay.size,
                |d| {
                    d.speed(1)
                        .range(sqyre_persist::bounds::OVERLAY_BUTTON_SIZE.range::<f32>())
                },
            );
            // Full-color logo: only alpha is applied on the face.
            {
                let mut opacity = i32::from(self.drafts.overlay.icon_color.a());
                let before = opacity;
                crate::widgets::drag_field(
                    ui,
                    FieldLabel::new(
                        egui_phosphor::regular::DROP,
                        "Opacity",
                        help::DE_OVERLAY_HUB_OPACITY,
                    ),
                    &mut opacity,
                    |d| d.range(0..=255).speed(1),
                );
                if opacity != before {
                    self.drafts.overlay.icon_color = crate::theme::with_alpha(
                        self.drafts.overlay.icon_color,
                        opacity.clamp(0, 255) as u8,
                    );
                }
            }
            return false;
        }
        crate::layout::Disclosure::new("Show only when image found", "de_overlay_gate").show(
            ui,
            |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        crate::widgets::Checkbox::new(
                            &mut self.drafts.overlay.gate.enabled,
                            "Enabled",
                        )
                        .tip(help::DE_OVERLAY_GATE),
                    );
                });
                ui.add_enabled_ui(self.drafts.overlay.gate.enabled, |ui| {
                    {
                        use sqyre_domain::CoordKind;
                        let area_val = self.drafts.overlay.gate.search_area.clone();
                        let area = CoordinateRef(area_val.clone());
                        let display = if area.is_empty() {
                            "(pick search area)"
                        } else {
                            area.as_str()
                        };
                        let clear_tip = (!area_val.is_empty()).then_some("Clear search area");
                        if crate::pickers::coord_ref_field(
                            ui,
                            catalog,
                            icons,
                            &mut self.prompts.window_picker,
                            crate::pickers::CoordRefFieldOpts {
                                kind: CoordKind::SearchArea,
                                value: &area_val,
                                icon: crate::icons::SEARCH_AREA,
                                pick_tip: "Pick search area…",
                                display,
                                program: area.program(),
                                color: None,
                                truncate: false,
                                clear_tip,
                            },
                            |ui, resp| {
                                if !area.is_empty() {
                                    previews.show_for_coordinate_ref(
                                        ui,
                                        resp,
                                        catalog,
                                        &area,
                                        CoordKind::SearchArea,
                                        help::DE_OVERLAY_GATE_AREA,
                                    );
                                } else {
                                    help::tip(resp.clone(), help::DE_OVERLAY_GATE_AREA);
                                }
                            },
                        ) {
                            self.drafts.overlay.gate.search_area.clear();
                        }
                    }
                    crate::layout::pair_leading(
                        ui,
                        |ui| {
                            if crate::widgets::entity_pick_button(
                                ui,
                                crate::icons::ITEM,
                                "Add / edit gate items",
                            )
                            .clicked()
                            {
                                self.prompts.window_picker = crate::pickers::ActivePicker::Items {
                                    search: String::new(),
                                    staged: self.drafts.overlay.gate.targets.clone(),
                                    staged_tags: None,
                                    inclusion_sort: None,
                                };
                            }
                        },
                        |ui| {
                            help::tip(
                                crate::layout::count_suffix(
                                    ui,
                                    self.drafts.overlay.gate.targets.len(),
                                ),
                                help::DE_OVERLAY_GATE_ITEMS,
                            );
                        },
                    );
                    if self.drafts.overlay.gate.targets.is_empty() {
                        ui.label(sqyre_domain::EMPTY_NONE);
                    } else {
                        let mut remove: Option<usize> = None;
                        let snapshot = self.drafts.overlay.gate.targets.clone();
                        let mut on_remove = |i| {
                            remove = Some(i);
                        };
                        crate::pickers::paint_even_icon_grid(
                            ui,
                            catalog,
                            icons,
                            &snapshot,
                            |_| true,
                            crate::pickers::IconGridKind::Targets { removable: true },
                            crate::pickers::IconGridOps {
                                on_remove: Some(&mut on_remove),
                                ..Default::default()
                            },
                        );
                        if let Some(i) = remove {
                            self.drafts.overlay.gate.targets.remove(i);
                        }
                    }
                    match_settings::paint_match_settings_advanced(
                        ui,
                        &mut self.drafts.overlay.gate.tolerance,
                        &mut self.drafts.overlay.gate.blur,
                        &mut self.drafts.overlay.gate.match_scale_percent,
                        &mut self.drafts.overlay.gate.match_method,
                        |ui, method| {
                            crate::layout::Disclosure::advanced("de_overlay_gate_adv").show(
                                ui,
                                |ui| {
                                    match_settings::paint_match_method(ui, method);
                                    crate::widgets::drag_field(
                                        ui,
                                        FieldLabel::new(
                                            egui_phosphor::regular::TIMER,
                                            "Interval",
                                            help::DE_OVERLAY_GATE_INTERVAL,
                                        ),
                                        &mut self.drafts.overlay.gate.interval_ms,
                                        |d| {
                                            d.speed(50)
                                                .range(
                                                    sqyre_persist::bounds::OVERLAY_GATE_INTERVAL_MS
                                                        .range::<u64>(),
                                                )
                                                .suffix(" ms")
                                        },
                                    );
                                },
                            );
                        },
                    );
                });
            },
        );
        // Size is common-path — keep it outside collapsed Appearance.
        crate::widgets::drag_field(
            ui,
            FieldLabel::new(egui_phosphor::regular::RULER, "Size", help::DE_OVERLAY_SIZE),
            &mut self.drafts.overlay.size,
            |d| {
                d.speed(1)
                    .range(sqyre_persist::bounds::OVERLAY_BUTTON_SIZE.range::<f32>())
            },
        );
        crate::layout::Disclosure::new("Appearance", "de_overlay_appearance").show(ui, |ui| {
            crate::layout::wrapped_row(ui, |ui| {
                crate::widgets::drag_field(
                    ui,
                    FieldLabel::new(
                        egui_phosphor::regular::CIRCLE,
                        "Corner radius",
                        help::DE_OVERLAY_RADIUS,
                    ),
                    &mut self.drafts.overlay.corner_radius,
                    |d| {
                        d.speed(0.5)
                            .range(sqyre_persist::bounds::OVERLAY_CORNER_RADIUS.range::<f32>())
                            .suffix(" px")
                    },
                );
                crate::widgets::drag_field(
                    ui,
                    FieldLabel::new(
                        egui_phosphor::regular::FRAME_CORNERS,
                        "Border width",
                        help::DE_OVERLAY_BORDER,
                    ),
                    &mut self.drafts.overlay.border_width,
                    |d| {
                        d.speed(0.1)
                            .range(sqyre_persist::bounds::OVERLAY_BORDER_WIDTH.range::<f32>())
                            .suffix(" px")
                    },
                );
            });
            ui.horizontal(|ui| {
                color_alpha_drag(ui, "Border", &mut self.drafts.overlay.border);
            });
            ui.horizontal(|ui| {
                color_alpha_drag(ui, "Background", &mut self.drafts.overlay.bg);
            });
            ui.horizontal(|ui| {
                color_alpha_drag(ui, "Icon", &mut self.drafts.overlay.icon_color);
            });
            crate::layout::pair_labeled(
                ui,
                egui_phosphor::regular::HAND_POINTING,
                "Icon hover",
                |ui| {
                    help::tip(
                        ui.color_edit_button_srgba(&mut self.drafts.overlay.icon_hover),
                        help::DE_OVERLAY_ICON_HOVER,
                    );
                },
            );
            if ui
                .add(crate::widgets::Button::text("Reset appearance to defaults"))
                .clicked()
            {
                self.drafts.overlay.reset_style();
            }
        });
        // This tab never commits a tag; the early returns above say the same.
        false
    }
}
