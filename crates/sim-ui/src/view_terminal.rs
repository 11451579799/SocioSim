use crate::state::{AppState, OscillatorKind, PrimaryChartMode, Timeframe, UiAction};
use crate::theme::UiPalette;
use crate::ui_widgets::{kv_row, panel_box, pill_chip, section_title};
use gpui_kit::component::chart::{AreaChart, CandlestickChart};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement as _, Styled, Window, div, px, relative,
};
use sim_core::{NUM_SECTORS, SectorId};

#[derive(Clone)]
struct CandleBar {
    label: SharedString,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
}

#[derive(Clone)]
struct SeriesPoint {
    label: SharedString,
    stock_idx: f64,
    fundamental: f64,
    real_gdp: f64,
    m1_scaled: f64,
    profit_pct: f64,
    occ: f64,
    cpi_pct: f64,
    wage_x100: f64,
    stability_pct: f64,
    temp_x50: f64,
}

/// Workspace 2: 宏观行情与盘口终端 (OKX / Zerodha Kite / 同花顺 真实金融交易端末风格)
pub fn render_terminal(
    pal: UiPalette,
    st: &AppState,
    on_action: impl Fn(UiAction, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let all_hist = &st.report_history;
    let take_n = st.timeframe.window_len().min(all_hist.len());
    let start_ix = all_hist.len().saturating_sub(take_n);
    let slice = &all_hist[start_ix..];

    let latest = slice.last();
    let prev = if slice.len() >= 2 {
        Some(&slice[slice.len() - 2])
    } else {
        None
    };
    let (stock, prev_stock, fundamental, q, efp, cpi_m, chartist) = match (latest, prev) {
        (Some(l), Some(p)) => (
            l.finance.stock_index,
            p.finance.stock_index,
            l.finance.fundamental_value,
            l.finance.mean_tobin_q,
            l.finance.mean_efp * 100.0,
            l.inflation_monthly * 100.0,
            l.finance.chartist_share * 100.0,
        ),
        (Some(l), None) => (
            l.finance.stock_index,
            100.0,
            l.finance.fundamental_value,
            l.finance.mean_tobin_q,
            l.finance.mean_efp * 100.0,
            l.inflation_monthly * 100.0,
            l.finance.chartist_share * 100.0,
        ),
        _ => (100.0, 100.0, 100.0, 1.0, 1.5, 0.0, 35.0),
    };
    let mom_pct = ((stock - prev_stock) / prev_stock.max(1.0)) * 100.0;
    let period_high = slice
        .iter()
        .map(|r| r.finance.stock_index)
        .fold(stock, f64::max);
    let period_low = slice
        .iter()
        .map(|r| r.finance.stock_index)
        .fold(stock, f64::min);

    let candles: Vec<CandleBar> = slice
        .iter()
        .enumerate()
        .map(|(i, r)| {
            let o = if i == 0 {
                if start_ix > 0 {
                    all_hist[start_ix - 1].finance.stock_index
                } else {
                    100.0
                }
            } else {
                slice[i - 1].finance.stock_index
            };
            let c = r.finance.stock_index;
            let wick = (o - c).abs().max(0.55) * 0.55;
            CandleBar {
                label: format!("T{}", r.tick).into(),
                open: o,
                high: o.max(c) + wick,
                low: (o.min(c) - wick).max(1.0),
                close: c,
            }
        })
        .collect();

    let series: Vec<SeriesPoint> = slice
        .iter()
        .map(|r| SeriesPoint {
            label: format!("T{}", r.tick).into(),
            stock_idx: r.finance.stock_index,
            fundamental: r.finance.fundamental_value,
            real_gdp: r.real_gdp,
            m1_scaled: r.money_supply_m1 * 0.45,
            profit_pct: r.marxian.general_profit_rate * 100.0,
            occ: r.marxian.organic_composition_occ,
            cpi_pct: r.inflation_monthly * 100.0,
            wage_x100: (r.nominal_wage - 1.0) * 100.0,
            stability_pct: r.politics.social_stability_index * 100.0,
            temp_x50: r.ecology.temperature_anomaly_c * 50.0,
        })
        .collect();

    // OKX / Kite / 同花顺 Instrument Quote Header Bar
    let mut tf_pills = h_flex().gap_1();
    for tf in Timeframe::ALL {
        let cb = on_action.clone();
        tf_pills = tf_pills.child(pill_chip(
            format!("tf_{:?}", tf),
            pal,
            tf.label(),
            tf == st.timeframe,
            pal.accent_teal,
            move |w, cx| cb(UiAction::SelectTimeframe(tf), w, cx),
        ));
    }
    let mode_candles = on_action.clone();
    let mode_spread = on_action.clone();

    let quote_strip =
        panel_box(pal).p_3().gap_2().child(
            h_flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_4()
                .child(
                    h_flex()
                        .items_center()
                        .gap_4()
                        .child(
                            v_flex()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_semibold()
                                        .text_color(pal.col(pal.ink_primary))
                                        .child("BH98-EQI / 内生信念股指"),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.col(pal.ink_muted))
                                        .child("Brock–Hommes × BGG Financial Accelerator"),
                                ),
                        )
                        .child(
                            v_flex()
                                .child(
                                    div()
                                        .text_xl()
                                        .font_semibold()
                                        .text_color(pal.col(if mom_pct >= 0.0 {
                                            pal.bull_green
                                        } else {
                                            pal.bear_red
                                        }))
                                        .child(format!("{:.2}", stock)),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(pal.col(if mom_pct >= 0.0 {
                                            pal.bull_green
                                        } else {
                                            pal.bear_red
                                        }))
                                        .child(format!("{:+.2}% (MoM)", mom_pct)),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_4()
                                .child(
                                    v_flex()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.col(pal.ink_muted))
                                                .child("基本面锚"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .child(format!("{:.2}", fundamental)),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.col(pal.ink_muted))
                                                .child("区间高/低"),
                                        )
                                        .child(div().text_xs().font_semibold().child(format!(
                                            "{:.1} / {:.1}",
                                            period_high, period_low
                                        ))),
                                )
                                .child(
                                    v_flex()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.col(pal.ink_muted))
                                                .child("Tobin Q / EFP"),
                                        )
                                        .child(
                                            div()
                                                .text_xs()
                                                .font_semibold()
                                                .text_color(pal.col(pal.accent_amber))
                                                .child(format!("{:.2} / {:.2}%", q, efp)),
                                        ),
                                )
                                .child(
                                    v_flex()
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(pal.col(pal.ink_muted))
                                                .child("趋势派占比 / CPI"),
                                        )
                                        .child(
                                            div().text_xs().font_semibold().child(format!(
                                                "{:.0}% / {:+.2}%",
                                                chartist, cpi_m
                                            )),
                                        ),
                                ),
                        ),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(pill_chip(
                            "mode_candles",
                            pal,
                            "OHLC K线",
                            st.chart_mode == PrimaryChartMode::Candles,
                            pal.bull_green,
                            move |w, cx| {
                                mode_candles(
                                    UiAction::SelectChartMode(PrimaryChartMode::Candles),
                                    w,
                                    cx,
                                )
                            },
                        ))
                        .child(pill_chip(
                            "mode_spread",
                            pal,
                            "股指 vs 基本面",
                            st.chart_mode == PrimaryChartMode::BubbleSpread,
                            pal.info_blue,
                            move |w, cx| {
                                mode_spread(
                                    UiAction::SelectChartMode(PrimaryChartMode::BubbleSpread),
                                    w,
                                    cx,
                                )
                            },
                        ))
                        .child(tf_pills),
                ),
        );

    // Primary Chart Panel
    let primary_chart_el = match st.chart_mode {
        PrimaryChartMode::Candles => CandlestickChart::new(candles)
            .id("term_candles")
            .x(|d| d.label.clone())
            .open(|d| d.open)
            .high(|d| d.high)
            .low(|d| d.low)
            .close(|d| d.close)
            .bullish(pal.hsla(pal.bull_green))
            .bearish(pal.hsla(pal.bear_red))
            .max_band_width(px(22.))
            .tick_margin((slice.len() / 8).max(1))
            .into_any_element(),
        PrimaryChartMode::BubbleSpread => AreaChart::new(series.clone())
            .id("term_bubble_area")
            .x(|d| d.label.clone())
            .y(|d| d.stock_idx)
            .stroke(pal.hsla(pal.bull_green))
            .fill(pal.hsla_alpha(pal.bull_green, 0.22))
            .natural()
            .name("市场股指")
            .y(|d| d.fundamental)
            .stroke(pal.hsla(pal.brass_accent))
            .fill(pal.hsla_alpha(pal.brass_accent, 0.14))
            .natural()
            .name("基本面估值锚")
            .y_axis(true)
            .tick_margin((slice.len() / 8).max(1))
            .into_any_element(),
    };

    // Secondary Synchronized Oscillator Selector & Chart
    let mut osc_pills = h_flex().gap_1p5().flex_wrap();
    for ok in OscillatorKind::ALL {
        let cb = on_action.clone();
        osc_pills = osc_pills.child(pill_chip(
            format!("osc_{:?}", ok),
            pal,
            ok.label_zh(),
            ok == st.oscillator,
            pal.accent_amber,
            move |w, cx| cb(UiAction::SelectOscillator(ok), w, cx),
        ));
    }

    let tick_m = (slice.len() / 8).max(1);
    let sec_chart_el = match st.oscillator {
        OscillatorKind::GdpAndM1 => AreaChart::new(series.clone())
            .id("osc_gdp_m1")
            .x(|d| d.label.clone())
            .y(|d| d.real_gdp)
            .stroke(pal.hsla(pal.accent_teal))
            .fill(pal.hsla_alpha(pal.accent_teal, 0.22))
            .natural()
            .name("Real GDP")
            .y(|d| d.m1_scaled)
            .stroke(pal.hsla(pal.brass_accent))
            .fill(pal.hsla_alpha(pal.brass_accent, 0.10))
            .natural()
            .name("0.45 × M1")
            .y_axis(true)
            .tick_margin(tick_m)
            .into_any_element(),
        OscillatorKind::ProfitVsOcc => AreaChart::new(series.clone())
            .id("osc_profit_occ")
            .x(|d| d.label.clone())
            .y(|d| d.profit_pct)
            .stroke(pal.hsla(pal.accent_amber))
            .fill(pal.hsla_alpha(pal.accent_amber, 0.20))
            .natural()
            .name("TRPF 利润率 %")
            .y(|d| d.occ)
            .stroke(pal.hsla(pal.info_blue))
            .fill(pal.hsla_alpha(pal.info_blue, 0.10))
            .natural()
            .name("资本有机构成 OCC")
            .y_axis(true)
            .tick_margin(tick_m)
            .into_any_element(),
        OscillatorKind::CpiAndWage => AreaChart::new(series.clone())
            .id("osc_cpi_wage")
            .x(|d| d.label.clone())
            .y(|d| d.cpi_pct)
            .stroke(pal.hsla(pal.bear_red))
            .fill(pal.hsla_alpha(pal.bear_red, 0.16))
            .natural()
            .name("月度通胀 %")
            .y(|d| d.wage_x100)
            .stroke(pal.hsla(pal.info_blue))
            .fill(pal.hsla_alpha(pal.info_blue, 0.10))
            .natural()
            .name("工资基准偏离 %")
            .y_axis(true)
            .tick_margin(tick_m)
            .into_any_element(),
        OscillatorKind::StabilityAndTemp => AreaChart::new(series.clone())
            .id("osc_stab_temp")
            .x(|d| d.label.clone())
            .y(|d| d.stability_pct)
            .stroke(pal.hsla(pal.bull_green))
            .fill(pal.hsla_alpha(pal.bull_green, 0.20))
            .natural()
            .name("社会稳定度 %")
            .y(|d| d.temp_x50)
            .stroke(pal.hsla(pal.bear_red))
            .fill(pal.hsla_alpha(pal.bear_red, 0.10))
            .natural()
            .name("温升×50")
            .y_axis(true)
            .tick_margin(tick_m)
            .into_any_element(),
    };

    let charts_column = v_flex()
        .flex_1()
        .gap_3()
        .child(
            panel_box(pal)
                .gap_2()
                .child(section_title(
                    pal,
                    "主图行情 (支持鼠标十字悬停查看 OHLC / 基本面偏离)",
                    Some(format!("窗口 {} 期", slice.len()).into()),
                ))
                .child(div().h(px(270.)).child(primary_chart_el)),
        )
        .child(
            panel_box(pal)
                .gap_2()
                .child(
                    h_flex()
                        .items_center()
                        .justify_between()
                        .child(section_title(pal, "同步宏观副图", None))
                        .child(osc_pills),
                )
                .child(div().h(px(195.)).child(sec_chart_el)),
        );

    // Right Orderbook-style 12-Sector Depth Book with Proportional Painted Depth Bars
    let prices = &st.engine.state.prices;
    let outputs = &st.engine.state.outputs;
    let labor_vals = latest
        .map(|r| r.marxian.labor_values)
        .unwrap_or([1.0; NUM_SECTORS]);
    let mean_lv = labor_vals.iter().sum::<f64>() / NUM_SECTORS as f64;
    let max_out = outputs.iter().copied().fold(1.0_f64, f64::max);

    let mut orderbook = panel_box(pal)
        .w(px(395.))
        .gap_2()
        .child(section_title(
            pal,
            "12 行业盘口深度簿 (点击高亮透视)",
            Some("KLEMS DEPTH".into()),
        ))
        .child(
            h_flex()
                .justify_between()
                .px_2()
                .text_xs()
                .text_color(pal.col(pal.ink_muted))
                .child("行业部门")
                .child("P_s  /  v_s锚    |    产出 Y_s"),
        );

    for s in 0..NUM_SECTORS {
        let active = s == st.selected_sector;
        let direct_v = (labor_vals[s] / mean_lv.max(1e-6)).max(0.05);
        let spread_pct = ((prices[s] - direct_v) / direct_v) * 100.0;
        let is_bull = prices[s] >= direct_v;
        let bar_hex = if is_bull {
            pal.bull_green
        } else {
            pal.bear_red
        };
        let fill_frac = (outputs[s] / max_out).clamp(0.08, 1.0) as f32;
        let cb = on_action.clone();

        orderbook = orderbook.child(
            div()
                .id(format!("ob_row_{s}"))
                .relative()
                .overflow_hidden()
                .rounded_sm()
                .border_1()
                .border_color(pal.col(if active {
                    pal.brass_accent
                } else {
                    pal.hairline
                }))
                .bg(pal.col(if active { pal.brass_soft } else { pal.inset }))
                .cursor_pointer()
                .on_click(move |_, w, cx| cb(UiAction::SelectSector(s), w, cx))
                .child(
                    div()
                        .absolute()
                        .top_0()
                        .right_0()
                        .h_full()
                        .w(relative(fill_frac))
                        .bg(pal.hsla_alpha(bar_hex, 0.16)),
                )
                .child(
                    h_flex()
                        .relative()
                        .items_center()
                        .justify_between()
                        .px_2p5()
                        .py_1()
                        .child(
                            div()
                                .text_xs()
                                .font_semibold()
                                .text_color(pal.col(if active {
                                    pal.brass_accent
                                } else {
                                    pal.ink_primary
                                }))
                                .child(SectorId::ALL[s].name_zh()),
                        )
                        .child(
                            h_flex()
                                .gap_3()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_semibold()
                                        .text_color(pal.col(bar_hex))
                                        .child(format!(
                                            "{:.3} / {:.2} ({:+.0}%)",
                                            prices[s], direct_v, spread_pct
                                        )),
                                )
                                .child(
                                    div()
                                        .w(px(48.))
                                        .text_right()
                                        .text_xs()
                                        .text_color(pal.col(pal.ink_secondary))
                                        .child(format!("{:.1}", outputs[s])),
                                ),
                        ),
                ),
        );
    }

    // Selected Sector Micro-Inspector directly below orderbook
    let cur_s = st.selected_sector;
    let sec_cap = st.engine.state.ledger.firm_capital_stock[cur_s];
    let sec_dep = st.engine.state.ledger.firm_deposits[cur_s].to_f64();
    let sec_loan = st.engine.state.ledger.bank_loans[cur_s].to_f64();
    let sec_inv = st.engine.state.inventories[cur_s];
    let sec_efp = st.engine.state.finance.sector_efp[cur_s] * 100.0;
    let sec_q = st.engine.state.finance.sector_tobin_q[cur_s];

    orderbook = orderbook.child(
        v_flex()
            .mt_1()
            .p_3()
            .gap_1()
            .rounded_md()
            .bg(pal.col(pal.card_elevated))
            .border_1()
            .border_color(pal.col(pal.brass_border))
            .child(section_title(
                pal,
                format!("盘口微操透视: [{}]", SectorId::ALL[cur_s].name_zh()),
                None,
            ))
            .child(kv_row(
                pal,
                "实物资本 K_s / 库存",
                format!("{:.1} / {:.1}", sec_cap, sec_inv),
                pal.ink_primary,
            ))
            .child(kv_row(
                pal,
                "存款 / 银行贷款",
                format!("{:.1} / {:.1}", sec_dep, sec_loan),
                pal.accent_amber,
            ))
            .child(kv_row(
                pal,
                "行业 Tobin Q / EFP",
                format!("{:.2} / {:.2}%", sec_q, sec_efp),
                pal.accent_teal,
            ))
            .child(kv_row(
                pal,
                "调控权重 α_s / ρ_s / β_s",
                format!(
                    "{:.0}% / {:.0}% / {:.0}%",
                    st.draft_policy.admin_price_weight[cur_s] * 100.0,
                    st.draft_policy.rationing_weight[cur_s] * 100.0,
                    st.draft_policy.bailout_rate[cur_s] * 100.0
                ),
                pal.brass_accent,
            )),
    );

    v_flex()
        .size_full()
        .gap_3()
        .child(quote_strip)
        .child(
            div().flex_1().min_h(px(220.)).overflow_y_scrollbar().child(
                h_flex()
                    .gap_4()
                    .items_start()
                    .pb_4()
                    .child(charts_column)
                    .child(orderbook),
            ),
        )
        .into_any_element()
}
