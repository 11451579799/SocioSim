use crate::state::{AppState, SqlPreset, UiAction};
use crate::theme::UiPalette;
use crate::ui_widgets::{
    brass_box, hoi_stat_badge, kv_row, panel_box, pill_chip, progress_meter_row, section_title,
    slider_control_row,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::chart::{BarChart, LineChart, RadarChart};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::{Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Entity, IntoElement, ParentElement, SharedString, Styled, Window, div,
    prelude::FluentBuilder as _, px,
};

#[derive(Clone)]
struct RadarMetricRow {
    axis: SharedString,
    market: f64,
    ogas: f64,
    angang: f64,
}

#[derive(Clone)]
struct BarMetricRow {
    label: SharedString,
    val: f64,
}

#[derive(Clone)]
struct HistPoint {
    tick_label: SharedString,
    gdp: f64,
}

/// Workspace 4: AI 竞技评测与列式回溯 (Pareto Radar + 4 Failure Diagnostics + Parquet 60 / DataFusion 56 SQL)
pub fn render_arena_replay(
    pal: UiPalette,
    st: &AppState,
    replay_slider: &Entity<SliderState>,
    on_action: impl Fn(UiAction, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let mut horizon_pills = h_flex().gap_1();
    for h in [60_u64, 120, 240] {
        let cb = on_action.clone();
        horizon_pills = horizon_pills.child(pill_chip(
            format!("ah_{h}"),
            pal,
            format!("{h} 期"),
            st.arena_horizon == h,
            pal.accent_teal,
            move |w, cx| cb(UiAction::SetArenaHorizon(h), w, cx),
        ));
    }

    let mut llm_pills = h_flex().gap_1();
    for model in ["gemini-2.5-pro", "gpt-4o", "deepseek-reasoner"] {
        let cb = on_action.clone();
        llm_pills = llm_pills.child(pill_chip(
            format!("llm_{model}"),
            pal,
            model,
            st.llm_model_id == model,
            pal.info_blue,
            move |w, cx| cb(UiAction::SelectLlmModel(model), w, cx),
        ));
    }

    let run_arena_cb = on_action.clone();
    let probe_llm_cb = on_action.clone();

    let header_bar = brass_box(pal)
        .p_3()
        .gap_2p5()
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_3()
                .child(
                    v_flex()
                        .gap_0p5()
                        .child(
                            div()
                                .text_sm()
                                .font_semibold()
                                .text_color(pal.col(pal.brass_accent))
                                .child("多目标帕累托竞技场 & 四类控制论失效诊断 (Sim-AI + POMDP)"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.col(pal.ink_muted))
                                .child(format!(
                                    "当前冲击注入: [{}] · 种子 #{} · 全程 i128 复式账本零误差校验",
                                    st.engine.state.active_shock.label_zh(),
                                    st.world_seed
                                )),
                        ),
                )
                .child(
                    h_flex().items_center().gap_2().child(horizon_pills).child(
                        Button::new("run_arena_btn")
                            .small()
                            .primary()
                            .label(if st.is_busy_arena {
                                "后台推演中..."
                            } else {
                                "运行 3 轨对比竞技"
                            })
                            .on_click(move |_, w, cx| {
                                run_arena_cb(UiAction::RunDetailedArena, w, cx)
                            }),
                    ),
                ),
        )
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_3()
                .pt_2()
                .border_t_1()
                .border_color(pal.col(pal.hairline))
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.col(pal.ink_muted))
                                .child("Live GenAI 调度器:"),
                        )
                        .child(llm_pills),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .max_w(px(520.))
                                .text_xs()
                                .text_color(pal.col(pal.ink_secondary))
                                .child(st.llm_log.clone()),
                        )
                        .child(
                            Button::new("probe_llm_btn")
                                .small()
                                .secondary()
                                .label(if st.is_busy_llm {
                                    "请求中..."
                                } else {
                                    "异步请求 LLM 决策"
                                })
                                .on_click(move |_, w, cx| {
                                    probe_llm_cb(UiAction::ProbeLlmDecision, w, cx)
                                }),
                        ),
                ),
        );

    // Arena Visual Section: Pareto Radar + Bars + Diagnostics
    let mut arena_section = v_flex().gap_3();
    if let Some(res) = &st.arena_result {
        let mkt = &res.market;
        let ogas = &res.ogas;
        let ang = &res.angang;

        let max_gdp = mkt
            .mean_real_gdp
            .max(ogas.mean_real_gdp)
            .max(ang.mean_real_gdp)
            .max(10.0);

        let radar_data = vec![
            RadarMetricRow {
                axis: "实际产出".into(),
                market: (mkt.mean_real_gdp / max_gdp) * 100.0,
                ogas: (ogas.mean_real_gdp / max_gdp) * 100.0,
                angang: (ang.mean_real_gdp / max_gdp) * 100.0,
            },
            RadarMetricRow {
                axis: "充分就业".into(),
                market: (1.0 - mkt.mean_unemployment) * 100.0,
                ogas: (1.0 - ogas.mean_unemployment) * 100.0,
                angang: (1.0 - ang.mean_unemployment) * 100.0,
            },
            RadarMetricRow {
                axis: "供给充裕".into(),
                market: (1.0 - mkt.mean_shortage_ratio * 2.0).clamp(0.1, 1.0) * 100.0,
                ogas: (1.0 - ogas.mean_shortage_ratio * 2.0).clamp(0.1, 1.0) * 100.0,
                angang: (1.0 - ang.mean_shortage_ratio * 2.0).clamp(0.1, 1.0) * 100.0,
            },
            RadarMetricRow {
                axis: "社会稳定".into(),
                market: mkt.mean_stability * 100.0,
                ogas: ogas.mean_stability * 100.0,
                angang: ang.mean_stability * 100.0,
            },
            RadarMetricRow {
                axis: "生态健康".into(),
                market: mkt.ecology_health * 100.0,
                ogas: ogas.ecology_health * 100.0,
                angang: ang.ecology_health * 100.0,
            },
            RadarMetricRow {
                axis: "价值贴合".into(),
                market: (1.0 - mkt.mean_price_value_deviation).clamp(0.1, 1.0) * 100.0,
                ogas: (1.0 - ogas.mean_price_value_deviation).clamp(0.1, 1.0) * 100.0,
                angang: (1.0 - ang.mean_price_value_deviation).clamp(0.1, 1.0) * 100.0,
            },
        ];

        let gdp_bars = vec![
            BarMetricRow {
                label: "混合市场".into(),
                val: mkt.mean_real_gdp,
            },
            BarMetricRow {
                label: "OGAS 计划".into(),
                val: ogas.mean_real_gdp,
            },
            BarMetricRow {
                label: "社会民主".into(),
                val: ang.mean_real_gdp,
            },
        ];

        let cards_row = h_flex()
            .gap_3()
            .child(hoi_stat_badge(
                pal,
                "Mixed-Market Baseline",
                format!("GDP {:.2}", mkt.mean_real_gdp),
                format!(
                    "失业 {:.1}% · 短缺 {:.2}% · 稳定 {:.1}%",
                    mkt.mean_unemployment * 100.0,
                    mkt.mean_shortage_ratio * 100.0,
                    mkt.mean_stability * 100.0
                ),
                pal.accent_amber,
            ))
            .child(hoi_stat_badge(
                pal,
                "OGAS Cybernetic Solver",
                format!("GDP {:.2}", ogas.mean_real_gdp),
                format!(
                    "失业 {:.1}% · 短缺 {:.2}% · 价值偏离 {:.1}%",
                    ogas.mean_unemployment * 100.0,
                    ogas.mean_shortage_ratio * 100.0,
                    ogas.mean_price_value_deviation * 100.0
                ),
                pal.accent_teal,
            ))
            .child(hoi_stat_badge(
                pal,
                "Social Democracy (Co-Determination)",
                format!("GDP {:.2}", ang.mean_real_gdp),
                format!(
                    "失业 {:.1}% · 短缺 {:.2}% · 稳定 {:.1}%",
                    ang.mean_unemployment * 100.0,
                    ang.mean_shortage_ratio * 100.0,
                    ang.mean_stability * 100.0
                ),
                pal.bull_green,
            ));

        let mut diag_panel = panel_box(pal).w(px(390.)).gap_2().child(section_title(
            pal,
            "OGAS vs 市场 四类失效诊断日志",
            None,
        ));
        for (i, d) in ogas.diagnostics.iter().enumerate() {
            let color = if d.severity > 0.55 {
                pal.bear_red
            } else if d.severity > 0.25 {
                pal.accent_amber
            } else {
                pal.bull_green
            };
            let id_static = match i {
                0 => "diag_0",
                1 => "diag_1",
                2 => "diag_2",
                _ => "diag_3",
            };
            diag_panel = diag_panel.child(progress_meter_row(
                id_static,
                pal,
                format!("{} — {}", d.mode_zh, d.summary_zh),
                d.severity * 100.0,
                format!("{:.0}分风险", d.severity * 100.0),
                color,
            ));
        }

        let charts_row = h_flex()
            .gap_3()
            .items_start()
            .child(
                panel_box(pal)
                    .flex_1()
                    .gap_2()
                    .child(section_title(
                        pal,
                        "六维帕累托雷达对比 (Market vs OGAS vs 社会民主)",
                        None,
                    ))
                    .child(
                        div().h(px(230.)).child(
                            RadarChart::new(radar_data)
                                .id("arena_radar")
                                .label(|d| d.axis.clone())
                                .value(|d| d.market)
                                .stroke(pal.hsla(pal.accent_amber))
                                .fill(pal.hsla_alpha(pal.accent_amber, 0.14))
                                .name("混合市场")
                                .value(|d| d.ogas)
                                .stroke(pal.hsla(pal.accent_teal))
                                .fill(pal.hsla_alpha(pal.accent_teal, 0.18))
                                .name("OGAS LP")
                                .value(|d| d.angang)
                                .stroke(pal.hsla(pal.bull_green))
                                .fill(pal.hsla_alpha(pal.bull_green, 0.16))
                                .name("社会民主")
                                .max_value(100.0)
                                .dot(),
                        ),
                    ),
            )
            .child(
                panel_box(pal)
                    .w(px(280.))
                    .gap_2()
                    .child(section_title(pal, "期均实际 GDP 对比", None))
                    .child(
                        div().h(px(230.)).child(
                            BarChart::new(gdp_bars)
                                .id("arena_gdp_bars")
                                .band(|d| d.label.clone())
                                .value(|d| d.val)
                                .value_axis(true),
                        ),
                    ),
            )
            .child(diag_panel);

        arena_section = arena_section.child(cards_row).child(charts_row);
    }

    // Bottom Half: History Time-Travel Scrubber + Parquet 60 / DataFusion 56 SQL Query Panel
    let hist = &st.report_history;
    let scrub_idx = st.replay_tick_idx.min(hist.len().saturating_sub(1));
    let scrub_rep = hist.get(scrub_idx);

    let hist_pts: Vec<HistPoint> = hist
        .iter()
        .map(|r| HistPoint {
            tick_label: format!("T{}", r.tick).into(),
            gdp: r.real_gdp,
        })
        .collect();

    let mut sql_pills = h_flex().gap_1p5().flex_wrap();
    for sp in SqlPreset::ALL {
        let cb = on_action.clone();
        sql_pills = sql_pills.child(pill_chip(
            format!("sql_{:?}", sp),
            pal,
            sp.label_zh(),
            sp == st.sql_preset,
            pal.accent_teal,
            move |w, cx| cb(UiAction::SelectSqlPreset(sp), w, cx),
        ));
    }
    let export_sql_cb = on_action.clone();

    let replay_panel = panel_box(pal)
        .flex_1()
        .gap_2()
        .child(section_title(
            pal,
            format!("列式时间旅行回溯 (共 {} 期)", hist.len()),
            scrub_rep.map(|r| format!("定格 Tick {}", r.tick).into()),
        ))
        .child(slider_control_row(
            pal,
            "历史时间轴拖动定位 (Time-Travel Scrubber)",
            "拖动滑块检查任一期横截面资产负债、利润率与供应链状态",
            scrub_rep
                .map(|r| format!("Tick {} / GDP {:.2}", r.tick, r.real_gdp))
                .unwrap_or_else(|| "T1".into()),
            pal.brass_accent,
            replay_slider,
        ))
        .when_some(scrub_rep, |this, r| {
            this.child(
                h_flex()
                    .gap_4()
                    .child(div().flex_1().child(kv_row(
                        pal,
                        "实际 GDP / 失业率",
                        format!("{:.2} / {:.2}%", r.real_gdp, r.unemployment_rate * 100.0),
                        pal.ink_primary,
                    )))
                    .child(div().flex_1().child(kv_row(
                        pal,
                        "TRPF / OCC",
                        format!(
                            "{:.2}% / {:.2}",
                            r.marxian.general_profit_rate * 100.0,
                            r.marxian.organic_composition_occ
                        ),
                        pal.accent_amber,
                    )))
                    .child(div().flex_1().child(kv_row(
                        pal,
                        "股指 / 碳温",
                        format!(
                            "{:.1} / {:.2}°C",
                            r.finance.stock_index, r.ecology.temperature_anomaly_c
                        ),
                        pal.accent_teal,
                    ))),
            )
        })
        .child(
            div().h(px(150.)).child(
                LineChart::new(hist_pts)
                    .id("replay_gdp_line")
                    .x(|d| d.tick_label.clone())
                    .y(|d| d.gdp)
                    .stroke(pal.hsla(pal.accent_teal))
                    .natural()
                    .y_axis(true)
                    .tick_margin((hist.len() / 8).max(1)),
            ),
        );

    let mut sql_panel = panel_box(pal)
        .w(px(520.))
        .gap_2()
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .child(section_title(
                    pal,
                    "Parquet 60 + DataFusion 56 SQL 分析",
                    None,
                ))
                .child(
                    Button::new("run_sql_btn")
                        .small()
                        .primary()
                        .label("落盘 Parquet 并执行 SQL")
                        .on_click(move |_, w, cx| export_sql_cb(UiAction::ExportAndRunSql, w, cx)),
                ),
        )
        .child(sql_pills)
        .child(
            div()
                .p_2()
                .rounded_sm()
                .bg(pal.col(pal.inset))
                .text_xs()
                .text_color(pal.col(pal.ink_muted))
                .child(st.sql_preset.sql()),
        );

    if let Some((headers, rows)) = &st.sql_preview {
        let mut hdr_row = h_flex()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(pal.col(pal.brass_border));
        for h in headers {
            hdr_row = hdr_row.child(
                div()
                    .flex_1()
                    .text_xs()
                    .font_semibold()
                    .text_color(pal.col(pal.brass_accent))
                    .child(h.clone()),
            );
        }
        let mut tbl = v_flex()
            .rounded_sm()
            .bg(pal.col(pal.inset))
            .p_1()
            .child(hdr_row);
        for row in rows {
            let mut r_el = h_flex()
                .gap_2()
                .px_2()
                .py_0p5()
                .border_b_1()
                .border_color(pal.hsla_alpha(pal.hairline, 0.4));
            for cell in row {
                r_el = r_el.child(
                    div()
                        .flex_1()
                        .text_xs()
                        .text_color(pal.col(pal.ink_primary))
                        .child(cell.clone()),
                );
            }
            tbl = tbl.child(r_el);
        }
        sql_panel = sql_panel.child(tbl);
    } else {
        sql_panel = sql_panel.child(
            div()
                .p_3()
                .rounded_md()
                .bg(pal.col(pal.inset))
                .text_xs()
                .text_color(pal.col(pal.ink_muted))
                .child("点击右上角“落盘 Parquet 并执行 SQL”即可实时运行 DataFusion 56 向量化引擎分析当前运行轨迹。"),
        );
    }

    div()
        .size_full()
        .overflow_y_scrollbar()
        .child(
            v_flex()
                .gap_3()
                .pb_4()
                .child(header_bar)
                .child(arena_section)
                .child(
                    h_flex()
                        .gap_4()
                        .items_start()
                        .child(replay_panel)
                        .child(sql_panel),
                ),
        )
        .into_any_element()
}
