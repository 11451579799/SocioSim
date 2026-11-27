use crate::experiments::PHYSICS_SLIDERS;
use crate::state::{AppState, UiAction};
use crate::theme::UiPalette;
use crate::ui_widgets::{kv_row, panel_box, pill_chip, section_title, switch_setting_row};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::{Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::{
    AnyElement, App, Bounds, Div, Entity, IntoElement, ParentElement, PathBuilder, Pixels, Styled,
    Window, canvas, div, fill, point, px, size,
};
use sim_core::{
    BankResolutionRegime, BudgetConstraint, ChaosModel, ChaosRegime, ChaosResult, CreditRegime,
    PhysicsPreset, PriceRegime, TechRegime, WageRegime, WorldPhysics,
};

pub fn render_chaos(
    pal: UiPalette,
    state: &AppState,
    sliders: &[Entity<SliderState>; PHYSICS_SLIDERS.len()],
    act: impl Fn(UiAction, &mut Window, &mut App) + Clone + 'static,
) -> AnyElement {
    let lab = &state.chaos;
    let mut draft = lab.physics_draft.clone();
    let validation = draft.validate_physics();
    let edited = draft != state.engine.state.world_physics;
    let presets = h_flex()
        .flex_wrap()
        .gap_1()
        .children(PhysicsPreset::ALL.map(|preset| {
            let act = act.clone();
            pill_chip(
                format!("physics_{preset:?}"),
                pal,
                preset_label(preset),
                draft == preset.physics(),
                pal.brass_accent,
                move |win, cx| act(UiAction::LoadPhysicsPreset(preset), win, cx),
            )
        }));
    let regimes = v_flex()
        .gap_3()
        .child(closure_choices(
            pal,
            "工资",
            draft.wage_regime,
            &[
                (WageRegime::PhillipsCurve, "菲利普斯曲线"),
                (WageRegime::RigidSticky, "粘性工资"),
                (WageRegime::MarketClearing, "市场出清"),
                (WageRegime::MarxianReserveArmy, "产业后备军"),
            ],
            |p, v| p.wage_regime = v,
            act.clone(),
        ))
        .child(closure_choices(
            pal,
            "价格",
            draft.price_regime,
            &[
                (PriceRegime::ExcessDemandTatonnement, "超额需求试探"),
                (PriceRegime::CostPlusMarkup, "成本加成"),
                (PriceRegime::LaborValueAnchored, "劳动价值锚"),
                (PriceRegime::FlexibleWalrasian, "瓦尔拉斯出清"),
                (PriceRegime::Administered, "管理定价"),
                (PriceRegime::BrockHommes, "Brock–Hommes"),
            ],
            |p, v| p.price_regime = v,
            act.clone(),
        ))
        .child(closure_choices(
            pal,
            "信用",
            draft.credit_regime,
            &[
                (CreditRegime::EndogenousDepositCreation, "内生存款创造"),
                (
                    CreditRegime::ReserveConstrainedLoanableFunds,
                    "储备约束可贷资金",
                ),
                (CreditRegime::StateQuotaPriority, "国家信贷配额"),
            ],
            |p, v| p.credit_regime = v,
            act.clone(),
        ))
        .child(closure_choices(
            pal,
            "银行处置",
            draft.bank_resolution_regime,
            &[
                (BankResolutionRegime::CapitalBufferCap, "资本缓冲上限"),
                (
                    BankResolutionRegime::InsolvencyWriteOffWithContagion,
                    "偿付失败核销与传染",
                ),
            ],
            |p, v| p.bank_resolution_regime = v,
            act.clone(),
        ))
        .child(closure_choices(
            pal,
            "技术",
            draft.tech_regime,
            &[
                (TechRegime::CapitalDeepeningTrpf, "资本深化与利润率下降"),
                (TechRegime::SchumpeterianEndogenous, "熊彼特内生创新"),
                (TechRegime::ExogenousTfp, "外生 TFP"),
            ],
            |p, v| p.tech_regime = v,
            act.clone(),
        ))
        .child(closure_choices(
            pal,
            "预算",
            draft.budget_constraint,
            &[
                (BudgetConstraint::LegacyPolicyDriven, "政策驱动"),
                (BudgetConstraint::HardBudget, "硬预算"),
                (
                    BudgetConstraint::SoftBudgetWithMonetaryBackstop,
                    "货币托底软预算",
                ),
            ],
            |p, v| p.budget_constraint = v,
            act.clone(),
        ));

    let numeric = v_flex()
        .gap_2()
        .children(
            PHYSICS_SLIDERS
                .into_iter()
                .zip(sliders)
                .map(|(spec, slider)| {
                    let value = *(spec.field)(&mut draft);
                    v_flex()
                        .gap_1()
                        .child(kv_row(
                            pal,
                            spec.label,
                            format!("{value:.2}"),
                            pal.accent_teal,
                        ))
                        .child(Slider::new(slider).horizontal())
                }),
        );
    let toggle_rationing = act.clone();
    let apply = act.clone();
    let mut editor = panel_box(pal)
        .child(section_title(
            pal,
            "世界物理",
            Some(
                if edited {
                    "有待应用的改动"
                } else {
                    "与主模拟一致"
                }
                .into(),
            ),
        ))
        .child(presets)
        .child(regimes)
        .child(switch_setting_row(
            "physics_rationing",
            pal,
            "硬配给",
            "由结构规则强制配给",
            draft.hard_rationing,
            move |checked, win, cx| {
                let checked = *checked;
                toggle_rationing(
                    UiAction::EditPhysics(Box::new(move |p| {
                        p.hard_rationing = checked;
                    })),
                    win,
                    cx,
                )
            },
        ))
        .child(numeric);
    match &validation {
        Ok(warnings) => {
            for warning in warnings {
                editor = editor.child(
                    div()
                        .text_xs()
                        .text_color(pal.col(pal.accent_amber))
                        .child(warning.clone()),
                );
            }
        }
        Err(error) => {
            editor = editor.child(
                div()
                    .text_sm()
                    .text_color(pal.col(pal.bear_red))
                    .child(error.clone()),
            );
        }
    }
    editor = editor.child(
        Button::new("apply-world-physics")
            .primary()
            .small()
            .label("应用至主模拟与 POMDP")
            .disabled(!edited || validation.is_err())
            .on_click(move |_, win, cx| apply(UiAction::ApplyPhysics, win, cx)),
    );

    let models = h_flex().flex_wrap().gap_1().children(
        [
            ChaosModel::KeenGoodwinMinsky,
            ChaosModel::BrockHommesAsset,
            ChaosModel::CobwebLaggedInventory,
            ChaosModel::LiveWorld,
        ]
        .map(|model| {
            let act = act.clone();
            pill_chip(
                format!("chaos_{model:?}"),
                pal,
                model_label(model),
                lab.model == model,
                pal.accent_teal,
                move |win, cx| act(UiAction::SelectChaosModel(model), win, cx),
            )
        }),
    );
    let mut experiment = panel_box(pal)
        .min_w(px(0.))
        .child(section_title(
            pal,
            "混沌与吸引子",
            Some("以当前物理草稿推演".into()),
        ))
        .child(models)
        .child(
            Button::new("run-chaos")
                .primary()
                .small()
                .disabled(lab.running || validation.is_err())
                .label(if lab.running {
                    "正在计算…"
                } else {
                    "运行混沌实验"
                })
                .on_click(move |_, win, cx| act(UiAction::RunChaos, win, cx)),
        );

    if let Some(error) = &lab.error {
        experiment = experiment.child(
            div()
                .text_sm()
                .text_color(pal.col(pal.bear_red))
                .child(error.clone()),
        );
    }
    if let Some((model, physics, result)) = &lab.result {
        let summary = if lab.model == *model && draft == *physics {
            "最近一次实验"
        } else {
            "上一组实验参数的结果"
        };
        experiment = experiment
            .child(section_title(
                pal,
                model_label(*model),
                Some(summary.into()),
            ))
            .child(kv_row(
                pal,
                "动力学形态",
                regime_label(result.regime),
                pal.brass_accent,
            ))
            .child(kv_row(
                pal,
                "最大 Lyapunov 指数 λ",
                result.lyapunov_lambda.map_or_else(
                    || "未估计".into(),
                    |lambda| format!("{lambda:+.6} / {}", result.lyapunov_time_unit),
                ),
                pal.accent_teal,
            ))
            .child(kv_row(
                pal,
                "积分步数",
                result.steps_completed.to_string(),
                pal.ink_primary,
            ));
        if let Some(last) = result.trajectory.last() {
            for (label, value) in result.state_labels.iter().zip(last) {
                experiment = experiment.child(kv_row(
                    pal,
                    format!("末态 · {label}"),
                    format!("{value:.6}"),
                    pal.ink_primary,
                ));
            }
            experiment = experiment
                .child(phase_plot(pal, result, 1))
                .child(phase_plot(pal, result, 2));
        }
    }

    div()
        .size_full()
        .overflow_y_scrollbar()
        .child(
            h_flex()
                .items_start()
                .gap_3()
                .child(editor.w(px(450.)).flex_shrink_0())
                .child(experiment.flex_1()),
        )
        .into_any_element()
}

fn closure_choices<T: Copy + PartialEq + 'static>(
    pal: UiPalette,
    label: &'static str,
    current: T,
    choices: &[(T, &'static str)],
    set: fn(&mut WorldPhysics, T),
    act: impl Fn(UiAction, &mut Window, &mut App) + Clone + 'static,
) -> Div {
    v_flex()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(pal.col(pal.ink_muted))
                .child(label),
        )
        .child(
            h_flex()
                .flex_wrap()
                .gap_1()
                .children(choices.iter().map(|&(value, name)| {
                    let act = act.clone();
                    pill_chip(
                        format!("physics_{label}_{name}"),
                        pal,
                        name,
                        current == value,
                        pal.accent_teal,
                        move |win, cx| {
                            act(
                                UiAction::EditPhysics(Box::new(move |physics| set(physics, value))),
                                win,
                                cx,
                            );
                        },
                    )
                })),
        )
}

fn phase_plot(pal: UiPalette, result: &ChaosResult, y_axis: usize) -> Div {
    let samples: Vec<_> = result
        .trajectory
        .iter()
        .filter_map(|p| {
            let (x, y) = (p[0], p[y_axis]);
            (x.is_finite() && y.is_finite()).then_some((x, y))
        })
        .collect();
    let ranges = samples.iter().fold(
        [
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
        ],
        |[xmin, xmax, ymin, ymax], &(x, y)| [xmin.min(x), xmax.max(x), ymin.min(y), ymax.max(y)],
    );
    v_flex()
        .gap_1()
        .child(
            div()
                .text_xs()
                .text_color(pal.col(pal.ink_secondary))
                .child(format!(
                    "相空间投影 · {} × {}",
                    result.state_labels[0], result.state_labels[y_axis]
                )),
        )
        .child(
            div()
                .w_full()
                .h(px(180.))
                .bg(pal.col(pal.inset))
                .rounded_md()
                .overflow_hidden()
                .child(
                    canvas(
                        move |_, _, _| samples,
                        move |bounds, samples, win, _| {
                            let [xmin, xmax, ymin, ymax] = ranges;
                            let normalize = |value: f64, min: f64, max: f64| {
                                if max > min {
                                    ((value - min) / (max - min)) as f32
                                } else {
                                    0.5
                                }
                            };
                            let project = |x, y| {
                                point(
                                    bounds.origin.x + bounds.size.width * x,
                                    bounds.origin.y + bounds.size.height * y,
                                )
                            };
                            let mut grid = PathBuilder::stroke(px(1.));
                            for i in 1..5 {
                                let t = i as f32 / 5.0;
                                grid.move_to(project(t, 0.));
                                grid.line_to(project(t, 1.));
                                grid.move_to(project(0., t));
                                grid.line_to(project(1., t));
                            }
                            if let Ok(path) = grid.build() {
                                win.paint_path(path, pal.grid_line());
                            }
                            let mut trace = PathBuilder::stroke(px(1.25));
                            let mut last = None;
                            for (x, y) in samples {
                                let pt = project(
                                    0.06 + 0.88 * normalize(x, xmin, xmax),
                                    0.94 - 0.88 * normalize(y, ymin, ymax),
                                );
                                if last.is_some() {
                                    trace.line_to(pt);
                                } else {
                                    trace.move_to(pt);
                                }
                                last = Some(pt);
                            }
                            if let Ok(path) = trace.build() {
                                win.paint_path(path, pal.hsla(pal.accent_teal));
                            }
                            if let Some(pt) = last {
                                win.paint_quad(fill(
                                    Bounds::<Pixels>::new(
                                        point(pt.x - px(2.), pt.y - px(2.)),
                                        size(px(4.), px(4.)),
                                    ),
                                    pal.hsla(pal.brass_accent),
                                ));
                            }
                        },
                    )
                    .size_full(),
                ),
        )
}

fn preset_label(preset: PhysicsPreset) -> &'static str {
    match preset {
        PhysicsPreset::Legacy => "经典",
        PhysicsPreset::KeynesianSfc => "凯恩斯 SFC",
        PhysicsPreset::Marxian => "马克思主义",
        PhysicsPreset::Dsge => "DSGE",
        PhysicsPreset::Austrian => "奥地利学派",
        PhysicsPreset::Ogas => "OGAS",
    }
}

fn model_label(model: ChaosModel) -> &'static str {
    match model {
        ChaosModel::KeenGoodwinMinsky => "Keen–Goodwin–Minsky",
        ChaosModel::BrockHommesAsset => "Brock–Hommes 资产",
        ChaosModel::CobwebLaggedInventory => "库存滞后蛛网",
        ChaosModel::LiveWorld => "主世界轨迹",
    }
}

fn regime_label(regime: ChaosRegime) -> &'static str {
    match regime {
        ChaosRegime::ConvergentFixedPoint => "收敛定点",
        ChaosRegime::LimitCycle => "极限环",
        ChaosRegime::ChaoticAttractor => "混沌吸引子",
        ChaosRegime::DivergentBreakdown => "发散崩溃",
        ChaosRegime::ObservedTrajectory => "观测轨迹",
    }
}
