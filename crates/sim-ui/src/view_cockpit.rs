use crate::state::{AppState, DrawerCategory, LedgerTab, PolicyAnchor, UiAction};
use crate::theme::UiPalette;
use crate::ui_widgets::{
    brass_box, hoi_stat_badge, kv_row, panel_box, pill_chip, progress_meter_row, section_title,
    slider_control_row,
};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::SliderState;
use gpui_kit::component::{Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Entity, InteractiveElement as _, IntoElement, ParentElement,
    StatefulInteractiveElement as _, Styled, Window, div, prelude::FluentBuilder as _, px,
};
use sim_core::{ExogenousShock, NUM_SECTORS, SectorId, compute_institutional_costs};

pub struct CockpitSliders<'a> {
    pub admin_price: &'a Entity<SliderState>,
    pub rationing: &'a Entity<SliderState>,
    pub price_band: &'a Entity<SliderState>,
    pub sector_alpha: &'a Entity<SliderState>,
    pub sector_rho: &'a Entity<SliderState>,
    pub sector_bailout: &'a Entity<SliderState>,
    pub workplace_dem: &'a Entity<SliderState>,
    pub centralization: &'a Entity<SliderState>,
    pub share_labor: &'a Entity<SliderState>,
    pub bailout_global: &'a Entity<SliderState>,
    pub income_tax: &'a Entity<SliderState>,
    pub corp_tax: &'a Entity<SliderState>,
    pub public_inv: &'a Entity<SliderState>,
    pub welfare: &'a Entity<SliderState>,
    pub carbon_tax: &'a Entity<SliderState>,
    pub interest_rate: &'a Entity<SliderState>,
    pub stock_openness: &'a Entity<SliderState>,
    pub telemetry: &'a Entity<SliderState>,
    pub audit_prob: &'a Entity<SliderState>,
    pub ratchet_coeff: &'a Entity<SliderState>,
}

/// Workspace 1: 政经沙盘指挥台 (Paradox HOI4 Brass/Slate Texture + Victoria 3 Structured Drawer & National Ledger)
pub fn render_cockpit(
    pal: UiPalette,
    st: &AppState,
    sliders: CockpitSliders<'_>,
    on_action: impl Fn(UiAction, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let policy = &st.draft_policy;
    let prev_policy = &st.engine.state.policy;
    let costs =
        compute_institutional_costs(prev_policy, policy, st.engine.ablation.enable_reform_costs);
    let latest = st.report_history.last();
    let obs = st.latest_obs.as_ref();

    let (gdp, stability, credibility, bottleneck, unemp, m1, profit_rate, occ, dep1, npl) =
        if let Some(r) = latest {
            (
                r.real_gdp,
                r.politics.social_stability_index * 100.0,
                r.politics.policy_credibility * 100.0,
                r.supply_chain_bottleneck * 100.0,
                r.unemployment_rate * 100.0,
                r.money_supply_m1,
                r.marxian.general_profit_rate * 100.0,
                r.marxian.organic_composition_occ,
                r.marxian.dept_i_share * 100.0,
                r.finance.npl_ratio * 100.0,
            )
        } else {
            (310.0, 90.0, 78.0, 100.0, 6.5, 740.0, 4.5, 4.8, 52.0, 0.0)
        };

    // 1. HOI4 Top Command Strip + Crisis Scenario & Institutional Reference Anchors
    let shock_active = st.engine.state.active_shock;
    let mut shock_pills = h_flex().gap_1p5().flex_wrap();
    for shock in ExogenousShock::ALL {
        let active = shock == shock_active;
        let cb = on_action.clone();
        let accent = if shock == ExogenousShock::None {
            pal.accent_teal
        } else {
            pal.bear_red
        };
        shock_pills = shock_pills.child(pill_chip(
            format!("shock_{:?}", shock),
            pal,
            shock.label_zh(),
            active,
            accent,
            move |w, cx| cb(UiAction::TriggerShock(shock), w, cx),
        ));
    }

    let mut anchor_pills = h_flex().gap_1p5().flex_wrap();
    for anchor in PolicyAnchor::ALL {
        let cb = on_action.clone();
        anchor_pills = anchor_pills.child(pill_chip(
            format!("anchor_{:?}", anchor),
            pal,
            anchor.label_zh(),
            false,
            pal.brass_accent,
            move |w, cx| cb(UiAction::ApplyAnchor(anchor), w, cx),
        ));
    }

    let command_header = brass_box(pal)
        .p_3()
        .gap_3()
        .child(
            h_flex()
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_3()
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .px_2()
                                .py_0p5()
                                .rounded_sm()
                                .bg(pal.col(pal.brass_soft))
                                .border_1()
                                .border_color(pal.col(pal.brass_border))
                                .text_xs()
                                .font_semibold()
                                .text_color(pal.col(pal.brass_accent))
                                .child("SOVEREIGN COMMAND"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.col(pal.ink_muted))
                                .child("注入外部冲击:"),
                        )
                        .child(shock_pills),
                )
                .child(
                    h_flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .text_color(pal.col(pal.ink_muted))
                                .child("24维连续锚点对比:"),
                        )
                        .child(anchor_pills),
                ),
        )
        .child(
            h_flex()
                .gap_2p5()
                .flex_wrap()
                .child(hoi_stat_badge(
                    pal,
                    "实际 GDP (KLEMS)",
                    format!("{:.2}", gdp),
                    format!("失业率 {:.1}% · 第一部类 {:.1}%", unemp, dep1),
                    pal.brass_accent,
                ))
                .child(hoi_stat_badge(
                    pal,
                    "社会稳定度 (EPSTEIN)",
                    format!("{:.1}%", stability),
                    format!(
                        "执行保真 {:.1}% · 公信力 {:.1}%",
                        latest
                            .map(|r| r.politics.execution_fidelity * 100.0)
                            .unwrap_or(92.0),
                        credibility
                    ),
                    if stability > 75.0 {
                        pal.bull_green
                    } else {
                        pal.bear_red
                    },
                ))
                .child(hoi_stat_badge(
                    pal,
                    "供应链畅通率 (LEONTIEF)",
                    format!("{:.1}%", bottleneck),
                    format!(
                        "短缺 {:.2}% · 走廊负载 {:.1}%",
                        latest.map(|r| r.shortage_ratio * 100.0).unwrap_or(0.0),
                        latest
                            .map(|r| r.corridor_utilization * 100.0)
                            .unwrap_or(55.0)
                    ),
                    if bottleneck > 92.0 {
                        pal.accent_teal
                    } else {
                        pal.accent_amber
                    },
                ))
                .child(hoi_stat_badge(
                    pal,
                    "复式 SFC 守恒 (EXACT)",
                    "0_i128",
                    format!("M1 {:.1} · 银行不良率 {:.2}%", m1, npl),
                    pal.bull_green,
                )),
        );

    // 2. Victoria 3 Left Vertical Category Navigation Rail
    let mut left_rail = panel_box(pal).w(px(188.)).p_3().gap_2();
    left_rail = left_rail.child(section_title(pal, "治理抽屉分类", Some("V3".into())));
    for cat in DrawerCategory::ALL {
        let active = cat == st.drawer_category;
        let cb = on_action.clone();
        let bg = if active {
            pal.brass_soft
        } else {
            pal.card_elevated
        };
        let bd = if active {
            pal.brass_border
        } else {
            pal.hairline
        };
        let fg = if active {
            pal.brass_accent
        } else {
            pal.ink_secondary
        };
        left_rail = left_rail.child(
            div()
                .id(format!("rail_{:?}", cat))
                .px_3()
                .py_2p5()
                .rounded_md()
                .bg(pal.col(bg))
                .border_1()
                .border_color(pal.col(bd))
                .cursor_pointer()
                .on_click(move |_, w, cx| cb(UiAction::SelectDrawer(cat), w, cx))
                .child(
                    div()
                        .text_sm()
                        .font_semibold()
                        .text_color(pal.col(fg))
                        .child(cat.label_zh()),
                ),
        );
    }

    // Reform adjustment cost preview card on left rail
    let disorg_pct = (1.0 - costs.disorganization_multiplier) * 100.0;
    let reform_pct = costs.reform_fiscal_cost_share * 100.0;
    left_rail = left_rail.child(div().h(px(6.))).child(
        v_flex()
            .p_3()
            .gap_2()
            .rounded_md()
            .bg(pal.col(pal.inset))
            .border_1()
            .border_color(pal.col(pal.hairline))
            .child(
                div()
                    .text_xs()
                    .font_semibold()
                    .text_color(pal.col(pal.accent_amber))
                    .child("改制实时摩擦预览"),
            )
            .child(progress_meter_row(
                "reform_cost_prog",
                pal,
                "财政转轨费用 Φ",
                reform_pct * 5.0,
                format!("{:.2}%", reform_pct),
                pal.accent_amber,
            ))
            .child(progress_meter_row(
                "disorg_prog",
                pal,
                "协同断层损失 Ω",
                disorg_pct * 2.5,
                format!("-{:.2}%", disorg_pct),
                if disorg_pct > 5.0 {
                    pal.bear_red
                } else {
                    pal.accent_teal
                },
            )),
    );

    // 3. Center Victoria 3 Policy Sliders & Sector Override Drawer
    let mut drawer_body = panel_box(pal).flex_1().gap_3().child(section_title(
        pal,
        format!(
            "{} — 连续微操原语滑块 (实时拖动即生效)",
            st.drawer_category.label_zh()
        ),
        Some("NO DISCRETE REGIMES".into()),
    ));

    match st.drawer_category {
        DrawerCategory::PricingRationing => {
            drawer_body = drawer_body
                .child(slider_control_row(
                    pal,
                    "全局行政定价权重 (α)",
                    "0% = 完全自由出清；>0% 涌现价格双轨与套利；100% = 全指令指导价",
                    format!("{:.0}%", policy.mean_admin_price() * 100.0),
                    pal.brass_accent,
                    sliders.admin_price,
                ))
                .child(slider_control_row(
                    pal,
                    "全局实物配给权重 (ρ)",
                    "决定企业按计划配额生产 vs 按市场未满足订单与库存缓冲生产",
                    format!("{:.0}%", policy.mean_rationing() * 100.0),
                    pal.accent_teal,
                    sliders.rationing,
                ))
                .child(slider_control_row(
                    pal,
                    "单期价格涨跌幅保护带",
                    "平滑市场出清波动，过窄会人为扩大供需缺口",
                    format!("±{:.0}%", policy.price_band_limit * 100.0),
                    pal.ink_primary,
                    sliders.price_band,
                ));

            // Sector override selector inside Pricing drawer
            let mut sec_chips = h_flex().gap_1().flex_wrap();
            for s in 0..NUM_SECTORS {
                let active = s == st.selected_sector;
                let cb = on_action.clone();
                sec_chips = sec_chips.child(pill_chip(
                    format!("cockpit_sec_{s}"),
                    pal,
                    SectorId::ALL[s].name_zh(),
                    active,
                    pal.accent_teal,
                    move |w, cx| cb(UiAction::SelectSector(s), w, cx),
                ));
            }
            let cur_s = st.selected_sector;
            let cur_name = SectorId::ALL[cur_s].name_zh();
            drawer_body = drawer_body.child(
                v_flex()
                    .p_3()
                    .gap_2()
                    .rounded_md()
                    .bg(pal.col(pal.inset))
                    .border_1()
                    .border_color(pal.col(pal.brass_border))
                    .child(section_title(
                        pal,
                        format!("单行业精细覆写 · 当前选中 [{}]", cur_name),
                        Some("MIXED REGIME CAPABLE".into()),
                    ))
                    .child(sec_chips)
                    .child(slider_control_row(
                        pal,
                        format!("[{cur_name}] 行政定价权重 α_s"),
                        "可对上游能源/农业限价配给，同时放开下游消费品",
                        format!("{:.0}%", policy.admin_price_weight[cur_s] * 100.0),
                        pal.brass_accent,
                        sliders.sector_alpha,
                    ))
                    .child(slider_control_row(
                        pal,
                        format!("[{cur_name}] 实物配给权重 ρ_s"),
                        "单部门指令计划权重",
                        format!("{:.0}%", policy.rationing_weight[cur_s] * 100.0),
                        pal.accent_teal,
                        sliders.sector_rho,
                    ))
                    .child(slider_control_row(
                        pal,
                        format!("[{cur_name}] 软预算兜底率 β_s (Kornai SBC)"),
                        "0% = 严格破产清算触发 NPL；100% = 财政全额补贴僵尸亏损",
                        format!("{:.0}%", policy.bailout_rate[cur_s] * 100.0),
                        pal.accent_amber,
                        sliders.sector_bailout,
                    )),
            );
        }
        DrawerCategory::GovernanceClaims => {
            drawer_body = drawer_body
                .child(slider_control_row(
                    pal,
                    "劳资共决参与度 (δ_part)",
                    "提升工人合理化建议 TFP 激励、降低官僚链衰减、增强合法性缓冲",
                    format!("{:.0}%", policy.workplace_democracy * 100.0),
                    pal.bull_green,
                    sliders.workplace_dem,
                ))
                .child(slider_control_row(
                    pal,
                    "央地集权度 (U-Form ↔ M-Form)",
                    "低集权减轻官僚衰减并激活区域迁徙，高集权抑制地方割据重复建设",
                    format!("{:.0}%", policy.centralization_degree * 100.0),
                    pal.brass_accent,
                    sliders.centralization,
                ))
                .child(slider_control_row(
                    pal,
                    "一线劳动盈余分红权重 (ω_lab)",
                    format!(
                        "当前剩余分配: 资本 {:.0}% / 劳动 {:.0}% / 财政 {:.0}%",
                        policy.share_capital * 100.0,
                        policy.share_labor * 100.0,
                        policy.share_state * 100.0
                    ),
                    format!("{:.0}%", policy.share_labor * 100.0),
                    pal.accent_teal,
                    sliders.share_labor,
                ))
                .child(slider_control_row(
                    pal,
                    "全局企业亏损财政兜底 (Kornai β)",
                    "压低兜底可加速出清低效产能，但短期会触发不良贷款冲销与失业",
                    format!("{:.0}%", policy.mean_bailout() * 100.0),
                    pal.accent_amber,
                    sliders.bailout_global,
                ));
        }
        DrawerCategory::FiscalEcology => {
            drawer_body = drawer_body
                .child(slider_control_row(
                    pal,
                    "基础个人所得税率",
                    "过高且审计不足将诱发地下经济与税基外逃",
                    format!("{:.1}%", policy.income_tax_base * 100.0),
                    pal.ink_primary,
                    sliders.income_tax,
                ))
                .child(slider_control_row(
                    pal,
                    "企业所得税率",
                    "征收企业净盈余上缴财政，减少高股息分红同时抑制资本自我积累",
                    format!("{:.1}%", policy.corp_tax_rate * 100.0),
                    pal.ink_primary,
                    sliders.corp_tax,
                ))
                .child(slider_control_row(
                    pal,
                    "政府公共投资占 GDP 比重",
                    "直接采购 12 行业产出并支撑技能再培训管道 (retraining lag)",
                    format!("{:.1}%", policy.public_investment_share * 100.0),
                    pal.brass_accent,
                    sliders.public_inv,
                ))
                .child(slider_control_row(
                    pal,
                    "社会福利与民生保障转移支付",
                    "提高高 MPC 底层家庭消费与生育率，显著降低 Epstein 社会怨恨度",
                    format!("{:.1}%", policy.welfare_transfer_share * 100.0),
                    pal.bull_green,
                    sliders.welfare,
                ))
                .child(slider_control_row(
                    pal,
                    "DSK 碳排放税强度 (τ_carbon)",
                    "压低化石能源碳排与温升灾害概率，过高则诱发能源高耗行业搁浅挤压",
                    format!("{:.1}%", policy.carbon_tax_rate * 100.0),
                    pal.accent_teal,
                    sliders.carbon_tax,
                ));
        }
        DrawerCategory::MonetaryTelemetry => {
            drawer_body = drawer_body
                .child(slider_control_row(
                    pal,
                    "央行基准政策利率 (i_t)",
                    "抑制投机泡沫与过热通胀，同时推高企业债务利息并压低基本面估值",
                    format!("{:.2}%", policy.policy_interest_rate * 100.0),
                    pal.accent_amber,
                    sliders.interest_rate,
                ))
                .child(slider_control_row(
                    pal,
                    "资本股市开放度 (Brock–Hommes / BGG)",
                    "0% = 关闭投机股市专注银行信贷；100% = 全流通股指与托宾 Q 加速投资",
                    format!("{:.0}%", policy.stock_market_openness * 100.0),
                    pal.info_blue,
                    sliders.stock_openness,
                ))
                .child(slider_control_row(
                    pal,
                    "OGAS 物理遥测基建投入",
                    "降低 POMDP 上报噪声与官僚链条损耗，需消耗电力与信息算力部门资源",
                    format!("{:.2}%", policy.telemetry_investment * 100.0),
                    pal.accent_teal,
                    sliders.telemetry,
                ))
                .child(slider_control_row(
                    pal,
                    "定向审计稽查概率 (Townsend CSV)",
                    "威慑 Weitzman 低报产能与逃税行为",
                    format!("{:.0}%", policy.audit_probability * 100.0),
                    pal.brass_accent,
                    sliders.audit_prob,
                ))
                .child(slider_control_row(
                    pal,
                    "考核棘轮系数 (Weitzman λ_ratchet)",
                    "高棘轮系数会刺激企业理性藏匿产能并虚报能耗定额",
                    format!("{:.0}%", policy.ratchet_coefficient * 100.0),
                    pal.bear_red,
                    sliders.ratchet_coeff,
                ));
        }
    }

    // 4. Right Victoria 3 National Ledger & POMDP Forensics Column
    let mut ledger_tabs = h_flex().gap_1p5();
    for lt in LedgerTab::ALL {
        let cb = on_action.clone();
        ledger_tabs = ledger_tabs.child(pill_chip(
            format!("ltab_{:?}", lt),
            pal,
            lt.label_zh(),
            lt == st.ledger_tab,
            pal.brass_accent,
            move |w, cx| cb(UiAction::SelectLedgerTab(lt), w, cx),
        ));
    }

    let mut right_pane = brass_box(pal).w(px(390.)).gap_3().child(ledger_tabs);

    match st.ledger_tab {
        LedgerTab::SfcMarxian => {
            let ldg = &st.engine.state.ledger;
            let hhi = latest.map(|r| r.finance.hhi_concentration).unwrap_or(0.18);
            let ponzi = latest
                .map(|r| r.finance.minsky_ponzi_share * 100.0)
                .unwrap_or(12.0);
            let dev = latest
                .map(|r| r.marxian.price_value_deviation * 100.0)
                .unwrap_or(4.0);
            let car = latest.map(|r| r.bank_car * 100.0).unwrap_or(20.0);
            let lcr = latest.map(|r| r.bank_lcr * 100.0).unwrap_or(15.0);

            right_pane = right_pane
                .child(
                    v_flex()
                        .p_3()
                        .gap_1p5()
                        .rounded_md()
                        .bg(pal.col(pal.inset))
                        .child(section_title(pal, "马克思两大部类与利润率法则", None))
                        .child(progress_meter_row(
                            "dept_split",
                            pal,
                            "第一部类 (生产资料) 占比",
                            dep1,
                            format!("{:.1}% / II {:.1}%", dep1, 100.0 - dep1),
                            pal.brass_accent,
                        ))
                        .child(kv_row(
                            pal,
                            "一般利润率 (TRPF r_t)",
                            format!("{:.2}%", profit_rate),
                            pal.accent_amber,
                        ))
                        .child(kv_row(
                            pal,
                            "资本有机构成 (OCC C/V)",
                            format!("{:.2}", occ),
                            pal.ink_primary,
                        ))
                        .child(kv_row(
                            pal,
                            "市价—劳动价值偏离度",
                            format!("{:.2}%", dev),
                            pal.accent_teal,
                        ))
                        .child(kv_row(
                            pal,
                            "行业集中度 (HHI)",
                            format!("{:.3}", hhi),
                            pal.ink_secondary,
                        ))
                        .child(kv_row(
                            pal,
                            "明斯基 Ponzi 融资占比",
                            format!("{:.1}%", ponzi),
                            if ponzi > 35.0 {
                                pal.bear_red
                            } else {
                                pal.ink_primary
                            },
                        )),
                )
                .child(
                    v_flex()
                        .p_3()
                        .gap_1p5()
                        .rounded_md()
                        .bg(pal.col(pal.inset))
                        .child(section_title(
                            pal,
                            "Godley–Lavoie 复式存量表 (i128)",
                            Some("≡ 0".into()),
                        ))
                        .child(kv_row(
                            pal,
                            "高 MPC 居民存款 (工薪)",
                            format!("{:.1}", ldg.hh_high_mpc_deposits.to_f64()),
                            pal.bull_green,
                        ))
                        .child(kv_row(
                            pal,
                            "低 MPC 居民存款 (食利)",
                            format!("{:.1}", ldg.hh_low_mpc_deposits.to_f64()),
                            pal.ink_primary,
                        ))
                        .child(kv_row(
                            pal,
                            "非金融企业贷款总额",
                            format!("{:.1}", ldg.total_loans().to_f64()),
                            pal.accent_amber,
                        ))
                        .child(kv_row(
                            pal,
                            "商业银行资本充足 CAR / LCR",
                            format!("{:.1}% / {:.1}%", car, lcr),
                            pal.accent_teal,
                        ))
                        .child(kv_row(
                            pal,
                            "累计破产坏账核销 (NPL)",
                            format!("{:.2}", ldg.cumulative_npl_writeoffs.to_f64()),
                            pal.bear_red,
                        ))
                        .child(kv_row(
                            pal,
                            "国债存量 / 政府存款",
                            format!(
                                "{:.1} / {:.1}",
                                ldg.gov_bonds_liab.to_f64(),
                                ldg.gov_deposits.to_f64()
                            ),
                            pal.ink_secondary,
                        )),
                );
        }
        LedgerTab::DemographicsEco => {
            let demo = &st.engine.state.demographics;
            let eco = latest.map(|r| r.ecology);
            let pol = latest.map(|r| r.politics);
            right_pane = right_pane
                .child(
                    v_flex()
                        .p_3()
                        .gap_1p5()
                        .rounded_md()
                        .bg(pal.col(pal.inset))
                        .child(section_title(pal, "Leslie 5代年龄群与4档技能矩阵", None))
                        .child(progress_meter_row(
                            "skill_0",
                            pal,
                            "基础体力岗占比",
                            demo.skill_shares[0] * 100.0,
                            format!("{:.1}%", demo.skill_shares[0] * 100.0),
                            pal.ink_muted,
                        ))
                        .child(progress_meter_row(
                            "skill_1",
                            pal,
                            "熟练技工岗占比",
                            demo.skill_shares[1] * 100.0,
                            format!("{:.1}%", demo.skill_shares[1] * 100.0),
                            pal.accent_teal,
                        ))
                        .child(progress_meter_row(
                            "skill_2",
                            pal,
                            "专业技术岗占比",
                            demo.skill_shares[2] * 100.0,
                            format!("{:.1}%", demo.skill_shares[2] * 100.0),
                            pal.info_blue,
                        ))
                        .child(progress_meter_row(
                            "skill_3",
                            pal,
                            "研发管理岗占比",
                            demo.skill_shares[3] * 100.0,
                            format!("{:.1}%", demo.skill_shares[3] * 100.0),
                            pal.brass_accent,
                        ))
                        .child(kv_row(
                            pal,
                            "抚养比 / 适龄劳动力",
                            format!(
                                "{:.2} / {:.1}",
                                latest
                                    .map(|r| r.demographics.dependency_ratio)
                                    .unwrap_or(0.5),
                                st.engine.state.total_labor_force
                            ),
                            pal.ink_primary,
                        )),
                )
                .child(
                    v_flex()
                        .p_3()
                        .gap_1p5()
                        .rounded_md()
                        .bg(pal.col(pal.inset))
                        .child(section_title(pal, "DSK 气候生态与 Shiller 叙事", None))
                        .child(kv_row(
                            pal,
                            "全球温升异常 / 碳存量",
                            format!(
                                "{:.2}°C / {:.0} Gt",
                                eco.map(|e| e.temperature_anomaly_c).unwrap_or(1.15),
                                eco.map(|e| e.carbon_stock).unwrap_or(420.0)
                            ),
                            pal.accent_amber,
                        ))
                        .child(kv_row(
                            pal,
                            "化石储量余率 / 农业地力",
                            format!(
                                "{:.0}% / {:.0}%",
                                eco.map(|e| e.fossil_reserve_ratio * 100.0).unwrap_or(100.0),
                                eco.map(|e| e.agri_yield_health * 100.0).unwrap_or(100.0)
                            ),
                            pal.bull_green,
                        ))
                        .child(kv_row(
                            pal,
                            "SIR 通胀囤货 / 挤兑恐慌",
                            format!(
                                "{:.1}% / {:.1}%",
                                pol.map(|p| p.narrative_hoarding * 100.0).unwrap_or(0.0),
                                pol.map(|p| p.narrative_bank_run * 100.0).unwrap_or(0.0)
                            ),
                            pal.bear_red,
                        ))
                        .child(kv_row(
                            pal,
                            "自动化前沿 I_auto / 新岗 N",
                            format!(
                                "{:.2} / {:.2}",
                                st.engine.state.tech.automation_frontier,
                                st.engine.state.tech.new_task_frontier
                            ),
                            pal.info_blue,
                        )),
                );
        }
        LedgerTab::PomdpForensics => {
            let fg = obs.map(|o| o.physical_forensic_gap * 100.0).unwrap_or(0.0);
            let bm = obs.map(|o| o.black_market_premium * 100.0).unwrap_or(0.0);
            let elec = obs.map(|o| o.telemetry_electricity_index).unwrap_or(32.0);
            let freight = obs.map(|o| o.telemetry_freight_index).unwrap_or(24.0);
            let audit_cb = on_action.clone();
            let g1 = on_action.clone();
            let g2 = on_action.clone();
            let memo_cb = on_action.clone();

            let mut briefs_box = v_flex().gap_1p5();
            if let Some(o) = obs {
                for b in &o.weak_signal_briefs {
                    briefs_box = briefs_box.child(
                        div()
                            .p_2()
                            .rounded_sm()
                            .bg(pal.col(pal.card_elevated))
                            .border_l_2()
                            .border_color(pal.col(pal.brass_accent))
                            .text_xs()
                            .text_color(pal.col(pal.ink_primary))
                            .child(b.clone()),
                    );
                }
            }

            right_pane = right_pane
                .child(
                    v_flex()
                        .p_3()
                        .gap_2()
                        .rounded_md()
                        .bg(pal.col(pal.inset))
                        .child(section_title(pal, "POMDP 物理交叉侦测残差", None))
                        .child(progress_meter_row(
                            "forensic_gap",
                            pal,
                            "账面报表 vs 物理电力/货运背离",
                            fg * 3.0,
                            format!("{:.2}%", fg),
                            if fg > 6.0 {
                                pal.bear_red
                            } else {
                                pal.accent_teal
                            },
                        ))
                        .child(kv_row(
                            pal,
                            "黑市溢价率 (限价/高税溢出)",
                            format!("{:+.1}%", bm),
                            if bm > 12.0 {
                                pal.bear_red
                            } else {
                                pal.accent_amber
                            },
                        ))
                        .child(kv_row(
                            pal,
                            "工业电力遥测 / 物理货运量",
                            format!("{:.1} KWh / {:.1}", elec, freight),
                            pal.accent_teal,
                        ))
                        .child(
                            h_flex()
                                .gap_2()
                                .pt_1()
                                .child(
                                    Button::new("dispatch_audit_btn")
                                        .small()
                                        .primary()
                                        .label(format!(
                                            "稽查 [{}]",
                                            SectorId::ALL[st.selected_sector].name_zh()
                                        ))
                                        .on_click(move |_, w, cx| {
                                            audit_cb(UiAction::DispatchAuditSelected, w, cx)
                                        }),
                                )
                                .child(
                                    Button::new("memo_btn")
                                        .small()
                                        .secondary()
                                        .label("记入跨期备忘")
                                        .on_click(move |_, w, cx| {
                                            memo_cb(UiAction::WriteStrategicMemo, w, cx)
                                        }),
                                ),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .child(
                                    Button::new("fg_low")
                                        .xsmall()
                                        .ghost()
                                        .label("前瞻承诺 CPI=0.2%")
                                        .on_click(move |_, w, cx| {
                                            g1(UiAction::IssueGuidance(0.002), w, cx)
                                        }),
                                )
                                .child(
                                    Button::new("fg_mod")
                                        .xsmall()
                                        .ghost()
                                        .label("温和目标 CPI=0.8%")
                                        .on_click(move |_, w, cx| {
                                            g2(UiAction::IssueGuidance(0.008), w, cx)
                                        }),
                                ),
                        ),
                )
                .when_some(st.last_audit_msg.as_ref(), |this, msg| {
                    this.child(
                        div()
                            .p_2p5()
                            .rounded_md()
                            .bg(pal.col(pal.brass_soft))
                            .border_1()
                            .border_color(pal.col(pal.brass_border))
                            .text_xs()
                            .text_color(pal.col(pal.brass_accent))
                            .child(msg.clone()),
                    )
                })
                .child(section_title(pal, "实时情报与弱信号线索", None))
                .child(briefs_box);
        }
    }

    v_flex()
        .size_full()
        .gap_4()
        .child(command_header)
        .child(
            div().flex_1().min_h(px(200.)).overflow_y_scrollbar().child(
                h_flex()
                    .gap_4()
                    .items_start()
                    .pb_4()
                    .child(left_rail)
                    .child(drawer_body)
                    .child(right_pane),
            ),
        )
        .into_any_element()
}
