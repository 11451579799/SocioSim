use crate::gpu_map::{CorridorDisplay, RegionDisplay};
use crate::state::{AppState, UiAction};
use crate::theme::UiPalette;
use crate::ui_widgets::{
    brass_box, kv_row, panel_box, pill_chip, section_title, switch_setting_row,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Bounds, InteractiveElement as _, IntoElement, ParentElement, PathBuilder,
    Pixels, StatefulInteractiveElement as _, Styled, Window, canvas, div, fill, point,
    prelude::FluentBuilder as _, px, relative,
};
use sim_core::{NUM_SECTORS, SectorId};

/// Workspace 3: 空间战略地图与消融实验 (GPUI Native Canvas + `wgpu 30` Adapter + Apple/Swiss Experiment Lab)
pub fn render_spatial_lab(
    pal: UiPalette,
    st: &AppState,
    regions: &[RegionDisplay],
    corridors: &[CorridorDisplay],
    on_action: impl Fn(UiAction, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let gpu = &st.gpu_probe;
    let regions_paint = regions.to_vec();
    let corridors_paint = corridors.to_vec();
    let grid_col = pal.grid_line();
    let bull = pal.hsla(pal.bull_green);
    let amber = pal.hsla(pal.accent_amber);
    let red = pal.hsla(pal.bear_red);
    let brass_glow = pal.hsla_alpha(pal.brass_accent, 0.25);

    // Interactive GPUI Vector Spatial Map + Corridor Heatmap Canvas
    let mut map_canvas_stack = div()
        .relative()
        .w_full()
        .h(px(360.))
        .rounded_lg()
        .overflow_hidden()
        .bg(pal.col(pal.inset))
        .border_1()
        .border_color(pal.col(pal.brass_border))
        .child(
            canvas(
                move |bounds, _, _| (bounds, regions_paint, corridors_paint),
                move |_bounds: Bounds<Pixels>,
                      (b, regs, corrs): (
                    Bounds<Pixels>,
                    Vec<RegionDisplay>,
                    Vec<CorridorDisplay>,
                ),
                      window,
                      _cx| {
                    let w = b.size.width;
                    let h = b.size.height;
                    // Draw subtle geographic graticule grid
                    for i in 1..6 {
                        let fx = i as f32 / 6.0;
                        let mut p = PathBuilder::stroke(px(1.0));
                        p.move_to(point(b.origin.x + w * fx, b.origin.y));
                        p.line_to(point(b.origin.x + w * fx, b.origin.y + h));
                        if let Ok(path) = p.build() {
                            window.paint_path(path, grid_col);
                        }
                    }
                    for j in 1..4 {
                        let fy = j as f32 / 4.0;
                        let mut p = PathBuilder::stroke(px(1.0));
                        p.move_to(point(b.origin.x, b.origin.y + h * fy));
                        p.line_to(point(b.origin.x + w, b.origin.y + h * fy));
                        if let Ok(path) = p.build() {
                            window.paint_path(path, grid_col);
                        }
                    }

                    // Draw directional logistics corridors colored by utilization ratio
                    for c in &corrs {
                        let p0 = point(b.origin.x + w * c.from_xy.0, b.origin.y + h * c.from_xy.1);
                        let p1 = point(b.origin.x + w * c.to_xy.0, b.origin.y + h * c.to_xy.1);
                        let col = if c.load_ratio > 0.82 {
                            red
                        } else if c.load_ratio > 0.62 {
                            amber
                        } else {
                            bull
                        };
                        let thick = ((c.capacity / 55.0) as f32).clamp(2.0, 5.5);
                        let mut path_b = PathBuilder::stroke(px(thick));
                        path_b.move_to(p0);
                        path_b.line_to(p1);
                        if let Ok(path) = path_b.build() {
                            window.paint_path(path, col);
                        }
                    }

                    // Highlight outer ambient rings under nodes
                    for r in &regs {
                        let cx = b.origin.x + w * r.norm_x;
                        let cy = b.origin.y + h * r.norm_y;
                        let rad = px(18.0 + (r.population_share as f32) * 32.0);
                        window.paint_quad(fill(
                            Bounds {
                                origin: point(cx - rad, cy - rad),
                                size: gpui_kit::size(rad * 2.0, rad * 2.0),
                            },
                            brass_glow,
                        ));
                    }
                },
            )
            .size_full(),
        );

    // Overlay clickable interactive Region Nodes directly on top of the canvas
    for r in regions {
        let active = r.index == st.selected_region;
        let cb = on_action.clone();
        let rx = (r.norm_x - 0.08).clamp(0.02, 0.80);
        let ry = (r.norm_y - 0.08).clamp(0.02, 0.80);
        let idx = r.index;
        map_canvas_stack =
            map_canvas_stack.child(
                div()
                    .id(format!("map_node_{idx}"))
                    .absolute()
                    .left(relative(rx))
                    .top(relative(ry))
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .bg(pal.col(if active {
                        pal.brass_soft
                    } else {
                        pal.card_elevated
                    }))
                    .border_1()
                    .border_color(pal.col(if active {
                        pal.brass_accent
                    } else {
                        pal.accent_teal
                    }))
                    .cursor_pointer()
                    .on_click(move |_, w, cx| cb(UiAction::SelectRegion(idx), w, cx))
                    .child(
                        v_flex()
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(pal.col(if active {
                                        pal.brass_accent
                                    } else {
                                        pal.ink_primary
                                    }))
                                    .child(r.name_zh.clone()),
                            )
                            .child(div().text_xs().text_color(pal.col(pal.ink_muted)).child(
                                format!(
                                    "人口 {:.0}% · 租 {:.2}",
                                    r.population_share * 100.0,
                                    r.land_rent_index
                                ),
                            )),
                    ),
            );
    }

    // Selected Region & Incident Corridors Card
    let sel_reg = regions.get(st.selected_region).or_else(|| regions.first());
    let spatial_metrics = st.report_history.last().map(|r| r.spatial);

    let mut corr_rows = v_flex().gap_1p5();
    for c in corridors {
        let highlight = sel_reg.is_some_and(|r| r.index == c.from_idx || r.index == c.to_idx);
        let col = if c.load_ratio > 0.82 {
            pal.bear_red
        } else if c.load_ratio > 0.62 {
            pal.accent_amber
        } else {
            pal.bull_green
        };
        corr_rows =
            corr_rows.child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .px_2p5()
                    .py_1()
                    .rounded_sm()
                    .bg(pal.col(if highlight {
                        pal.card_elevated
                    } else {
                        pal.inset
                    }))
                    .border_1()
                    .border_color(pal.col(if highlight {
                        pal.brass_border
                    } else {
                        pal.hairline
                    }))
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(pal.col(pal.ink_primary))
                            .child(format!("{} ↔ {}", c.from_name, c.to_name)),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .child(div().text_xs().text_color(pal.col(pal.ink_muted)).child(
                                format!(
                                    "运力 {:.0} · 费率 {:.2}%",
                                    c.capacity,
                                    c.freight_cost_rate * 100.0
                                ),
                            ))
                            .child(
                                div()
                                    .text_xs()
                                    .font_semibold()
                                    .text_color(pal.col(col))
                                    .child(format!("负载 {:.1}%", c.load_ratio * 100.0)),
                            ),
                    ),
            );
    }

    let left_map_col = v_flex()
        .flex_1()
        .gap_3()
        .child(
            brass_box(pal)
                .gap_2()
                .child(section_title(
                    pal,
                    "5 大经济区与 6 条省际物流拓扑图 (点击节点查看)",
                    Some(if gpu.available && gpu.shader_validated {
                        format!(
                            "GPUI 矢量地图 · WGSL 已验证 · {} ({})",
                            gpu.adapter_name, gpu.backend_label
                        )
                        .into()
                    } else {
                        "GPUI 矢量回退 · wgpu 适配器或 WGSL 不可用".into()
                    }),
                ))
                .child(map_canvas_stack),
        )
        .child(
            panel_box(pal)
                .gap_2()
                .child(section_title(
                    pal,
                    sel_reg
                        .map(|r| {
                            format!(
                                "区域焦点 [{}]: {} · ({:.1}°E, {:.1}°N) · {}",
                                r.id, r.name_zh, r.lon, r.lat, r.specialization
                            )
                        })
                        .unwrap_or_else(|| "区域焦点".into()),
                    spatial_metrics.map(|m| {
                        format!(
                            "迁移率 {:.2}% · 拥堵拖累 {:.2}%",
                            m.migration_flow_rate * 100.0,
                            m.congestion_drag * 100.0
                        )
                        .into()
                    }),
                ))
                .child(corr_rows),
        );

    // Right Column: Apple Settings / Swiss Minimalism Ablation Switch Board + Pilot Probe + KLEMS Table
    let ab = &st.engine.ablation;
    let sw = |id: &'static str, title: &'static str, desc: &'static str, checked: bool| {
        let cb = on_action.clone();
        switch_setting_row(id, pal, title, desc, checked, move |_, w, cx| {
            cb(UiAction::ToggleAblation(id), w, cx);
        })
    };

    let pilot_cb = on_action.clone();
    let seed_42 = on_action.clone();
    let seed_2026 = on_action.clone();

    let mut ab_panel = panel_box(pal)
        .w(px(460.))
        .gap_2()
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .child(section_title(
                    pal,
                    "科学消融机制开关与种子沙盒 (Apple HIG)",
                    None,
                ))
                .child(
                    h_flex()
                        .gap_1()
                        .child(pill_chip(
                            "seed_42",
                            pal,
                            "Seed #42",
                            st.world_seed == 42,
                            pal.accent_teal,
                            move |w, cx| seed_42(UiAction::ResetWorld(42), w, cx),
                        ))
                        .child(pill_chip(
                            "seed_2026",
                            pal,
                            "Seed #2026",
                            st.world_seed == 2026,
                            pal.accent_teal,
                            move |w, cx| seed_2026(UiAction::ResetWorld(2026), w, cx),
                        )),
                ),
        )
        .child(sw(
            "reform_costs",
            "非对称改革成本 Φ 与协同断层 Ω",
            "Kornai/Blanchard-Kremer 转轨衰退机制",
            ab.enable_reform_costs,
        ))
        .child(sw(
            "wage_rigidity",
            "名义工资向下刚性 (Bewley 1999)",
            "衰退期宁可裁员也不轻易降名义工资",
            ab.enable_downward_wage_rigidity,
        ))
        .child(sw(
            "endog_credit",
            "内生商业银行信贷创造 (CAR/LCR)",
            "McLeay et al. 贷款同步创造存款与 LOLR",
            ab.enable_endogenous_bank_credit,
        ))
        .child(sw(
            "dem_tfp",
            "基层共决 TFP 激励",
            "车间参与度内生提高全要素生产率",
            ab.enable_workplace_democracy_tfp,
        ))
        .child(sw(
            "trpf",
            "自动化替代与一般利润率下降 (TRPF)",
            "Acemoglu-Restrepo + OCC 资本深化",
            ab.enable_capital_deepening_trpf,
        ))
        .child(sw(
            "finance",
            "Brock–Hommes 股市与 BGG 加速器",
            "异质信念泡沫、托宾 Q 与明斯基脆弱度",
            ab.enable_financial_accelerator,
        ))
        .child(sw(
            "demographics",
            "Leslie 年龄迁移与 4 档技能滞后",
            "老龄化财政挤压与再培训管道滞后",
            ab.enable_demographics,
        ))
        .child(sw(
            "ecology",
            "DSK 碳损伤与确定性泊松灾害",
            "化石资源耗竭、农业再生与气候冲击",
            ab.enable_ecology,
        ))
        .child(sw(
            "politics",
            "Epstein 怨恨罢工与 Shiller 叙事",
            "停工损失、执行衰减与政策公信力",
            ab.enable_politics,
        ));

    // Dual-Control Pilot Experiment Sandbox (PomdpEnvironment::launch_pilot_experiment)
    ab_panel = ab_panel.child(
        v_flex()
            .p_3()
            .gap_2()
            .rounded_md()
            .bg(pal.col(pal.inset))
            .border_1()
            .border_color(pal.col(pal.brass_border))
            .child(
                h_flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_xs()
                            .font_semibold()
                            .text_color(pal.col(pal.brass_accent))
                            .child("POMDP 局部 A/B 试点探针 (零污染主世界)"),
                    )
                    .child(
                        Button::new("run_pilot_btn")
                            .small()
                            .primary()
                            .label(format!(
                                "试点 [{}] 6 期",
                                SectorId::ALL[st.selected_sector].name_zh()
                            ))
                            .on_click(move |_, w, cx| pilot_cb(UiAction::RunPilotSandbox, w, cx)),
                    ),
            )
            .when_some(st.last_pilot.as_ref(), |this, rep| {
                this.child(kv_row(
                    pal,
                    format!("试点行业: {}", rep.sector_name_zh),
                    format!(
                        "观测均值 GDP {:.2} · 短缺 {:.2}% · 通胀 {:+.2}%",
                        rep.mean_observed_gdp,
                        rep.mean_observed_shortage * 100.0,
                        rep.mean_observed_inflation * 100.0
                    ),
                    pal.bull_green,
                ))
            }),
    );

    // Compact OECD KLEMS 12-Sector matrix table
    let mut klems_list = v_flex()
        .p_3()
        .gap_1()
        .rounded_md()
        .bg(pal.col(pal.inset))
        .child(section_title(
            pal,
            "OECD ICIO 12 行业当前 KLEMS 技术矩阵",
            None,
        ));
    let tech = &st.engine.state.tech;
    for s in 0..NUM_SECTORS {
        klems_list = klems_list.child(kv_row(
            pal,
            SectorId::ALL[s].name_zh(),
            format!(
                "l={:.3}  k={:.2}  TFP={:.2}",
                tech.direct_labor[s], tech.capital_coeff[s], tech.tfp[s]
            ),
            pal.ink_secondary,
        ));
    }

    let right_col = v_flex()
        .w(px(460.))
        .gap_3()
        .child(ab_panel)
        .child(klems_list);

    div()
        .size_full()
        .overflow_y_scrollbar()
        .child(
            h_flex()
                .gap_4()
                .items_start()
                .pb_4()
                .child(left_map_col)
                .child(right_col),
        )
        .into_any_element()
}
