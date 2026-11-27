use crate::experiments::{Conservation, MESO_EVENT_PAGE_SIZE, MesoReport};
use crate::state::{AppState, UiAction};
use crate::theme::UiPalette;
use crate::ui_widgets::{
    kv_row, panel_box, pill_chip, section_title, slider_control_row, switch_setting_row,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{AnyElement, App, Div, Entity, IntoElement, ParentElement, Styled, Window, div, px};
use sim_core::{MONEY_SCALE, MesoMode};

pub fn render_contagion(
    pal: UiPalette,
    state: &AppState,
    severity: &Entity<SliderState>,
    steps: &Entity<SliderState>,
    act: impl Fn(UiAction, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let lab = &state.meso;
    let request = &lab.request;
    let modes = h_flex().flex_wrap().gap_1().children(
        [
            MesoMode::CashOnly,
            MesoMode::TradeCredit,
            MesoMode::EmergencyCredit,
        ]
        .map(|mode| {
            let act = act.clone();
            pill_chip(
                format!("meso_{mode:?}"),
                pal,
                mode_label(mode),
                request.mode == mode,
                pal.accent_teal,
                move |win, cx| act(UiAction::SelectMesoMode(mode), win, cx),
            )
        }),
    );
    let toggle_context = act.clone();
    let run = act.clone();
    let mut controls = panel_box(pal)
        .child(section_title(
            pal,
            "中观传染",
            Some(format!("世界种子 #{}", state.world_seed).into()),
        ))
        .child(
            div()
                .text_xs()
                .text_color(pal.col(pal.ink_secondary))
                .child("选择要追踪的结算模式，三种模式使用同一网络和冲击。"),
        )
        .child(modes)
        .child(switch_setting_row(
            "meso-world-context",
            pal,
            "借用主世界",
            "使用当前价格、库存滞后与外部冲击",
            request.use_world_context,
            move |_, win, cx| toggle_context(UiAction::ToggleMesoContext, win, cx),
        ))
        .child(slider_control_row(
            pal,
            "断供强度",
            "默认选择供应网络枢纽",
            format!("{:.0}%", request.shock_severity * 100.0),
            pal.accent_teal,
            severity,
        ))
        .child(slider_control_row(
            pal,
            "清算期数",
            "每期校验账本",
            request.steps.to_string(),
            pal.accent_teal,
            steps,
        ))
        .child(
            Button::new("run-meso")
                .primary()
                .small()
                .disabled(lab.running)
                .label(if lab.running {
                    "正在清算三种模式…"
                } else {
                    "运行三模式对比"
                })
                .on_click(move |_, win, cx| run(UiAction::RunMeso, win, cx)),
        );
    if let Some(error) = &lab.error {
        controls = controls.child(
            div()
                .text_sm()
                .text_color(pal.col(pal.bear_red))
                .child(error.clone()),
        );
    }

    let mut results = v_flex().flex_1().min_w(px(0.)).gap_3();
    if let Some(report) = &lab.result {
        results = results
            .child(render_comparison(pal, report))
            .child(render_event_trail(
                pal,
                report,
                lab.selected_event,
                lab.event_page,
                act,
            ));
    } else {
        results = results.child(
            panel_box(pal)
                .child(section_title(pal, "三模式对比与因果事件", None))
                .child(
                    div()
                        .text_sm()
                        .text_color(pal.col(pal.ink_secondary))
                        .child("推演后可比较供给损失、违约与救助结果，并检查每笔传导事件。"),
                ),
        );
    }
    div()
        .size_full()
        .overflow_y_scrollbar()
        .child(
            h_flex()
                .items_start()
                .gap_3()
                .child(controls.w(px(345.)).flex_shrink_0())
                .child(results),
        )
        .into_any_element()
}

fn render_comparison(pal: UiPalette, report: &MesoReport) -> Div {
    let cohort = report
        .shock
        .supplier_id
        .as_deref()
        .or(report.shock.region.as_deref())
        .or(report.shock.sector.as_deref())
        .unwrap_or("供应网络");
    let cards = h_flex()
        .items_start()
        .flex_wrap()
        .gap_2()
        .children(report.comparison.iter().map(|row| {
            let active = row.mode == report.mode;
            let exact = row.conservation.is_exact();
            panel_box(pal)
                .gap_1()
                .flex_1()
                .min_w(px(205.))
                .border_color(pal.col(if active {
                    pal.brass_border
                } else {
                    pal.hairline
                }))
                .child(section_title(
                    pal,
                    mode_label(row.mode),
                    active.then(|| "事件追踪".into()),
                ))
                .child(kv_row(
                    pal,
                    "总产出",
                    decimal_amount(row.production.0),
                    pal.ink_primary,
                ))
                .child(kv_row(
                    pal,
                    "未交付",
                    decimal_amount(row.unfilled_orders.0),
                    pal.ink_primary,
                ))
                .child(kv_row(
                    pal,
                    "违约注销",
                    decimal_amount(row.defaults.0),
                    pal.ink_primary,
                ))
                .child(kv_row(
                    pal,
                    "银行损失",
                    decimal_amount(row.bank_losses.0),
                    pal.ink_primary,
                ))
                .child(kv_row(
                    pal,
                    "应急贷款",
                    decimal_amount(row.emergency_credit.0),
                    pal.ink_primary,
                ))
                .child(kv_row(
                    pal,
                    "缺现 / 破产",
                    format!("{} / {}", row.illiquid_firms, row.insolvent_firms),
                    pal.ink_primary,
                ))
                .child(kv_row(
                    pal,
                    "i128 账本差额",
                    delta_label(&row.conservation),
                    if exact { pal.bull_green } else { pal.bear_red },
                ))
        }));
    let verified = report
        .snapshots
        .iter()
        .filter(|row| {
            row.conservation.balanced
                && row.conservation.net_financial_assets
                    == row.conservation.expected_net_financial_assets
        })
        .count();
    let balanced = report.conservation.is_exact() && verified == report.snapshots.len();
    let opening = report.conservation.initial_net_financial_assets.0;
    let closing = report.conservation.final_net_financial_assets.0;
    panel_box(pal)
        .child(section_title(
            pal,
            "三模式对比",
            Some(
                format!(
                    "种子 #{} · {} 期 · {} 断供 {:.0}% / {} 期",
                    report.seed,
                    report.steps,
                    cohort,
                    report.shock.severity * 100.0,
                    report.shock.duration,
                )
                .into(),
            ),
        ))
        .child(cards)
        .child(kv_row(
            pal,
            "净金融资产原值 · 期初 → 期末",
            format!("{opening} → {closing}"),
            if balanced {
                pal.bull_green
            } else {
                pal.bear_red
            },
        ))
        .child(kv_row(
            pal,
            format!("i128 差额 · 每单位 {} 原值", report.conservation.scale),
            delta_label(&report.conservation),
            if balanced {
                pal.bull_green
            } else {
                pal.bear_red
            },
        ))
        .child(kv_row(
            pal,
            "校验通过的快照",
            format!("{verified} / {}（含期初）", report.snapshots.len()),
            if balanced {
                pal.bull_green
            } else {
                pal.bear_red
            },
        ))
}

fn render_event_trail(
    pal: UiPalette,
    report: &MesoReport,
    selected: usize,
    page: usize,
    act: impl Fn(UiAction, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    let pages = report.events.len().div_ceil(MESO_EVENT_PAGE_SIZE);
    let mut panel = panel_box(pal).child(section_title(
        pal,
        "因果事件",
        Some(
            format!(
                "已留存 {} / {} 条",
                report.events.len(),
                report.trace.total_events
            )
            .into(),
        ),
    ));
    let Some(event) = report.events.get(selected) else {
        return panel.child(div().text_sm().child("本次推演没有可追踪事件。"));
    };
    let (trail, complete) = report.causal_trail(selected);
    let mut detail = panel_box(pal)
        .gap_2()
        .child(section_title(
            pal,
            event.description.clone(),
            Some(event.timestamp.clone().into()),
        ))
        .child(kv_row(
            pal,
            "事件与留存链起点",
            format!("{} · {}", event.id, event.root_cause_event_id),
            pal.ink_primary,
        ))
        .child(kv_row(
            pal,
            "交易双方",
            format!("{} → {}", event.source, event.target),
            pal.ink_primary,
        ))
        .child(kv_row(
            pal,
            "金额原值 (i128)",
            event.amount.0.to_string(),
            pal.accent_teal,
        ));
    if let Some(snapshot) = report
        .snapshots
        .iter()
        .find(|snapshot| snapshot.step == event.step)
    {
        let ledger = &snapshot.conservation;
        detail = detail.child(kv_row(
            pal,
            "本期净金融资产原值 / 预期",
            format!(
                "{} / {}",
                ledger.net_financial_assets.0, ledger.expected_net_financial_assets.0
            ),
            if ledger.balanced
                && ledger.net_financial_assets == ledger.expected_net_financial_assets
            {
                pal.bull_green
            } else {
                pal.bear_red
            },
        ));
    }
    if let Some(invoice) = &event.invoice_id {
        detail = detail.child(kv_row(pal, "发票", invoice.clone(), pal.ink_primary));
    }
    for posting in &event.postings {
        detail = detail.child(kv_row(
            pal,
            format!("{} · {}", posting.node_id, posting.account),
            format!("{:+}", posting.amount.0),
            pal.ink_primary,
        ));
    }
    detail = detail
        .child(section_title(
            pal,
            "因果链",
            Some(
                if complete {
                    "从留存起点至所选事件"
                } else {
                    "部分上游事件未留存"
                }
                .into(),
            ),
        ))
        .children(trail.into_iter().map(|event| {
            kv_row(
                pal,
                format!("T{} · {}", event.step, event.id),
                event.description.clone(),
                pal.ink_primary,
            )
        }));
    panel = panel.child(detail);

    let first = page * MESO_EVENT_PAGE_SIZE;
    let prev = act.clone();
    let next = act.clone();
    panel
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    Button::new("meso-prev")
                        .small()
                        .secondary()
                        .label("上一页")
                        .disabled(page == 0)
                        .on_click(move |_, win, cx| {
                            prev(UiAction::SetMesoEventPage(page.saturating_sub(1)), win, cx)
                        }),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(pal.col(pal.ink_secondary))
                        .child(format!("第 {} / {} 页", page + 1, pages)),
                )
                .child(
                    Button::new("meso-next")
                        .small()
                        .secondary()
                        .label("下一页")
                        .disabled(page + 1 >= pages)
                        .on_click(move |_, win, cx| {
                            next(UiAction::SetMesoEventPage(page + 1), win, cx)
                        }),
                ),
        )
        .children(
            report
                .events
                .iter()
                .enumerate()
                .skip(first)
                .take(MESO_EVENT_PAGE_SIZE)
                .map(|(index, event)| {
                    let act = act.clone();
                    let button = Button::new(format!("meso-event-{}", event.id)).small();
                    let button = if index == selected {
                        button.primary()
                    } else {
                        button.secondary()
                    };
                    button
                        .label(format!(
                            "T{:02} · {} · {} · {} → {}",
                            event.step, event.id, event.description, event.source, event.target
                        ))
                        .on_click(move |_, win, cx| act(UiAction::SelectMesoEvent(index), win, cx))
                }),
        )
}

fn mode_label(mode: MesoMode) -> &'static str {
    match mode {
        MesoMode::CashOnly => "现金交易",
        MesoMode::TradeCredit => "贸易信用",
        MesoMode::EmergencyCredit => "应急授信",
    }
}

fn delta_label(ledger: &Conservation) -> String {
    ledger
        .delta()
        .map_or_else(|| "差额超出 i128 范围".into(), |delta| delta.to_string())
}

fn decimal_amount(raw: i128) -> String {
    let magnitude = raw.unsigned_abs();
    let scaled = MONEY_SCALE as u128;
    let sign = if raw < 0 { "-" } else { "" };
    format!("{sign}{}.{:06}", magnitude / scaled, magnitude % scaled)
}
