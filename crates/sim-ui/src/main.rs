mod experiments;
mod gpu_map;
mod state;
mod theme;
mod ui_widgets;
mod view_arena_replay;
mod view_chaos;
mod view_cockpit;
mod view_contagion;
mod view_spatial_lab;
mod view_terminal;

use experiments::{MESO_EVENT_PAGE_SIZE, MesoReport, PHYSICS_SLIDERS};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{
    Sizable as _, StyledExt as _, Theme as GpuiTheme, ThemeMode as GpuiThemeMode, h_flex, v_flex,
};
use gpui_kit::{
    App, AppContext as _, Bounds, Context, Entity, IntoElement, ParentElement, Render, Styled,
    Subscription, TitlebarOptions, Window, WindowBounds, WindowOptions, div, px, size,
};
use sim_ai::{GenAiAllocator, run_detailed_arena_from_world, run_market_vs_ogas_arena};
use sim_core::chaos::run_chaos_experiment_with_engine;
use sim_core::meso::{MesoContext, run_meso_experiment_with_context};
use sim_core::{AblationConfig, ChaosModel, ChaosRequest, NUM_SECTORS};
use sim_data::DataLakeStore;
use state::{AppState, UiAction, WorkspaceTab};
use std::time::Duration;
use theme::ThemeMode;
use view_cockpit::CockpitSliders;

struct SliderBank {
    admin_price: Entity<SliderState>,
    rationing: Entity<SliderState>,
    price_band: Entity<SliderState>,
    sector_alpha: Entity<SliderState>,
    sector_rho: Entity<SliderState>,
    sector_bailout: Entity<SliderState>,
    workplace_dem: Entity<SliderState>,
    centralization: Entity<SliderState>,
    share_labor: Entity<SliderState>,
    bailout_global: Entity<SliderState>,
    income_tax: Entity<SliderState>,
    corp_tax: Entity<SliderState>,
    public_inv: Entity<SliderState>,
    welfare: Entity<SliderState>,
    carbon_tax: Entity<SliderState>,
    interest_rate: Entity<SliderState>,
    stock_openness: Entity<SliderState>,
    telemetry: Entity<SliderState>,
    audit_prob: Entity<SliderState>,
    ratchet_coeff: Entity<SliderState>,
    replay_scrubber: Entity<SliderState>,
    world_physics: [Entity<SliderState>; PHYSICS_SLIDERS.len()],
    meso_severity: Entity<SliderState>,
    meso_steps: Entity<SliderState>,
}

struct SocioSimRootView {
    state: AppState,
    sliders: SliderBank,
    _subs: Vec<Subscription>,
    tokio_rt: tokio::runtime::Runtime,
}

impl SocioSimRootView {
    fn new(
        gpu_probe: gpu_map::WgpuProbeResult,
        tokio_rt: tokio::runtime::Runtime,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut state = AppState::new(gpu_probe);
        let p = &state.draft_policy;
        let sel_s = state.selected_sector;

        let mk_slider = |cx: &mut Context<Self>, min: f32, max: f32, step: f32, val: f64| {
            cx.new(move |_| {
                SliderState::new()
                    .min(min)
                    .max(max)
                    .step(step)
                    .default_value(val as f32)
            })
        };

        let sliders = SliderBank {
            admin_price: mk_slider(cx, 0.0, 1.0, 0.01, p.mean_admin_price()),
            rationing: mk_slider(cx, 0.0, 1.0, 0.01, p.mean_rationing()),
            price_band: mk_slider(cx, 0.02, 0.50, 0.01, p.price_band_limit),
            sector_alpha: mk_slider(cx, 0.0, 1.0, 0.01, p.admin_price_weight[sel_s]),
            sector_rho: mk_slider(cx, 0.0, 1.0, 0.01, p.rationing_weight[sel_s]),
            sector_bailout: mk_slider(cx, 0.0, 1.0, 0.01, p.bailout_rate[sel_s]),
            workplace_dem: mk_slider(cx, 0.0, 1.0, 0.01, p.workplace_democracy),
            centralization: mk_slider(cx, 0.0, 1.0, 0.01, p.centralization_degree),
            share_labor: mk_slider(cx, 0.0, 0.80, 0.01, p.share_labor),
            bailout_global: mk_slider(cx, 0.0, 1.0, 0.01, p.mean_bailout()),
            income_tax: mk_slider(cx, 0.0, 0.50, 0.01, p.income_tax_base),
            corp_tax: mk_slider(cx, 0.0, 0.50, 0.01, p.corp_tax_rate),
            public_inv: mk_slider(cx, 0.05, 0.40, 0.01, p.public_investment_share),
            welfare: mk_slider(cx, 0.0, 0.22, 0.005, p.welfare_transfer_share),
            carbon_tax: mk_slider(cx, 0.0, 0.25, 0.005, p.carbon_tax_rate),
            interest_rate: mk_slider(cx, 0.0, 0.20, 0.0025, p.policy_interest_rate),
            stock_openness: mk_slider(cx, 0.0, 1.0, 0.01, p.stock_market_openness),
            telemetry: mk_slider(cx, 0.0, 0.07, 0.002, p.telemetry_investment),
            audit_prob: mk_slider(cx, 0.0, 1.0, 0.02, p.audit_probability),
            ratchet_coeff: mk_slider(cx, 0.0, 0.80, 0.02, p.ratchet_coefficient),
            replay_scrubber: mk_slider(cx, 1.0, 240.0, 1.0, (state.replay_tick_idx + 1) as f64),
            world_physics: PHYSICS_SLIDERS.map(|spec| {
                let value = *(spec.field)(&mut state.chaos.physics_draft);
                mk_slider(cx, 0.0, spec.max, spec.step, value)
            }),
            meso_severity: mk_slider(cx, 0.0, 1.0, 0.05, state.meso.request.shock_severity),
            meso_steps: mk_slider(cx, 1.0, 60.0, 1.0, state.meso.request.steps as f64),
        };

        let mut subs = Vec::new();
        macro_rules! bind_slider {
            ($entity:expr, $apply:expr) => {{
                let f = $apply;
                subs.push(cx.subscribe(&$entity, move |this, _, ev, cx| {
                    if let SliderEvent::Change(SliderValue::Single(v)) = ev {
                        f(this, *v as f64);
                        this.state.draft_policy.sanitize();
                        cx.notify();
                    }
                }));
            }};
        }

        bind_slider!(sliders.admin_price, |this: &mut Self, v| {
            this.state.draft_policy.admin_price_weight = [v; NUM_SECTORS];
        });
        bind_slider!(sliders.rationing, |this: &mut Self, v| {
            this.state.draft_policy.rationing_weight = [v; NUM_SECTORS];
        });
        bind_slider!(sliders.price_band, |this: &mut Self, v| {
            this.state.draft_policy.price_band_limit = v;
        });
        bind_slider!(sliders.sector_alpha, |this: &mut Self, v| {
            let s = this.state.selected_sector;
            this.state.draft_policy.admin_price_weight[s] = v;
        });
        bind_slider!(sliders.sector_rho, |this: &mut Self, v| {
            let s = this.state.selected_sector;
            this.state.draft_policy.rationing_weight[s] = v;
        });
        bind_slider!(sliders.sector_bailout, |this: &mut Self, v| {
            let s = this.state.selected_sector;
            this.state.draft_policy.bailout_rate[s] = v;
        });
        bind_slider!(sliders.workplace_dem, |this: &mut Self, v| {
            this.state.draft_policy.workplace_democracy = v;
        });
        bind_slider!(sliders.centralization, |this: &mut Self, v| {
            this.state.draft_policy.centralization_degree = v;
        });
        bind_slider!(sliders.share_labor, |this: &mut Self, v: f64| {
            let lab = v.clamp(0.0, 0.85);
            let rem = (1.0 - lab).max(0.0);
            this.state.draft_policy.share_labor = lab;
            this.state.draft_policy.share_capital = rem * 0.72;
            this.state.draft_policy.share_state = rem * 0.28;
        });
        bind_slider!(sliders.bailout_global, |this: &mut Self, v| {
            this.state.draft_policy.bailout_rate = [v; NUM_SECTORS];
        });
        bind_slider!(sliders.income_tax, |this: &mut Self, v| {
            this.state.draft_policy.income_tax_base = v;
        });
        bind_slider!(sliders.corp_tax, |this: &mut Self, v| {
            this.state.draft_policy.corp_tax_rate = v;
        });
        bind_slider!(sliders.public_inv, |this: &mut Self, v| {
            this.state.draft_policy.public_investment_share = v;
        });
        bind_slider!(sliders.welfare, |this: &mut Self, v| {
            this.state.draft_policy.welfare_transfer_share = v;
        });
        bind_slider!(sliders.carbon_tax, |this: &mut Self, v| {
            this.state.draft_policy.carbon_tax_rate = v;
        });
        bind_slider!(sliders.interest_rate, |this: &mut Self, v| {
            this.state.draft_policy.policy_interest_rate = v;
        });
        bind_slider!(sliders.stock_openness, |this: &mut Self, v| {
            this.state.draft_policy.stock_market_openness = v;
        });
        bind_slider!(sliders.telemetry, |this: &mut Self, v| {
            this.state.draft_policy.telemetry_investment = v;
        });
        bind_slider!(sliders.audit_prob, |this: &mut Self, v| {
            this.state.draft_policy.audit_probability = v;
        });
        bind_slider!(sliders.ratchet_coeff, |this: &mut Self, v| {
            this.state.draft_policy.ratchet_coefficient = v;
        });
        for (spec, slider) in PHYSICS_SLIDERS.into_iter().zip(&sliders.world_physics) {
            subs.push(cx.subscribe(slider, move |this, _, ev, cx| {
                if let SliderEvent::Change(SliderValue::Single(value)) = ev {
                    *(spec.field)(&mut this.state.chaos.physics_draft) =
                        (f64::from(*value) * 100.0).round() / 100.0;
                    cx.notify();
                }
            }));
        }
        subs.push(cx.subscribe(&sliders.meso_severity, |this, _, ev, cx| {
            if let SliderEvent::Change(SliderValue::Single(value)) = ev {
                this.state.meso.request.shock_severity =
                    (f64::from(*value) * 100.0).round() / 100.0;
                cx.notify();
            }
        }));
        subs.push(cx.subscribe(&sliders.meso_steps, |this, _, ev, cx| {
            if let SliderEvent::Change(SliderValue::Single(value)) = ev {
                this.state.meso.request.steps = *value as usize;
                cx.notify();
            }
        }));
        subs.push(cx.subscribe(&sliders.replay_scrubber, |this, _, ev, cx| {
            if let SliderEvent::Change(SliderValue::Single(v)) = ev {
                let len = this.state.report_history.len();
                if len > 0 {
                    this.state.replay_tick_idx = ((*v as usize).saturating_sub(1)).min(len - 1);
                    cx.notify();
                }
            }
        }));

        let mut root = Self {
            state,
            sliders,
            _subs: subs,
            tokio_rt,
        };
        // Pre-populate 60-tick Pareto comparison cleanly in background right after launch
        root.spawn_arena_job(60, cx);
        root
    }

    fn sync_all_sliders(&self, win: &mut Window, cx: &mut Context<Self>) {
        let p = &self.state.draft_policy;
        let s = self.state.selected_sector;
        let sync = |ent: &Entity<SliderState>, v: f64, win: &mut Window, cx: &mut Context<Self>| {
            ent.update(cx, |st, cx| st.set_value(v as f32, win, cx));
        };
        sync(&self.sliders.admin_price, p.mean_admin_price(), win, cx);
        sync(&self.sliders.rationing, p.mean_rationing(), win, cx);
        sync(&self.sliders.price_band, p.price_band_limit, win, cx);
        sync(&self.sliders.sector_alpha, p.admin_price_weight[s], win, cx);
        sync(&self.sliders.sector_rho, p.rationing_weight[s], win, cx);
        sync(&self.sliders.sector_bailout, p.bailout_rate[s], win, cx);
        sync(&self.sliders.workplace_dem, p.workplace_democracy, win, cx);
        sync(
            &self.sliders.centralization,
            p.centralization_degree,
            win,
            cx,
        );
        sync(&self.sliders.share_labor, p.share_labor, win, cx);
        sync(&self.sliders.bailout_global, p.mean_bailout(), win, cx);
        sync(&self.sliders.income_tax, p.income_tax_base, win, cx);
        sync(&self.sliders.corp_tax, p.corp_tax_rate, win, cx);
        sync(&self.sliders.public_inv, p.public_investment_share, win, cx);
        sync(&self.sliders.welfare, p.welfare_transfer_share, win, cx);
        sync(&self.sliders.carbon_tax, p.carbon_tax_rate, win, cx);
        sync(&self.sliders.interest_rate, p.policy_interest_rate, win, cx);
        sync(
            &self.sliders.stock_openness,
            p.stock_market_openness,
            win,
            cx,
        );
        sync(&self.sliders.telemetry, p.telemetry_investment, win, cx);
        sync(&self.sliders.audit_prob, p.audit_probability, win, cx);
        sync(&self.sliders.ratchet_coeff, p.ratchet_coefficient, win, cx);
        sync(
            &self.sliders.replay_scrubber,
            (self.state.replay_tick_idx + 1) as f64,
            win,
            cx,
        );
    }

    fn sync_sector_sliders(&self, win: &mut Window, cx: &mut Context<Self>) {
        let p = &self.state.draft_policy;
        let s = self.state.selected_sector;
        self.sliders.sector_alpha.update(cx, |st, cx| {
            st.set_value(p.admin_price_weight[s] as f32, win, cx)
        });
        self.sliders.sector_rho.update(cx, |st, cx| {
            st.set_value(p.rationing_weight[s] as f32, win, cx)
        });
        self.sliders
            .sector_bailout
            .update(cx, |st, cx| st.set_value(p.bailout_rate[s] as f32, win, cx));
    }

    fn spawn_playback_loop(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(420))
                    .await;
                let keep_going = weak
                    .update(cx, |this, cx| {
                        if !this.state.is_playing {
                            return false;
                        }
                        let n = this.state.play_speed;
                        this.state.step_ticks(n);
                        cx.notify();
                        true
                    })
                    .unwrap_or(false);
                if !keep_going {
                    break;
                }
            }
        })
        .detach();
    }

    fn spawn_arena_job(&mut self, horizon: u64, cx: &mut Context<Self>) {
        self.state.is_busy_arena = true;
        let opening = self.state.engine.fork();
        let baseline = self.state.draft_policy.clone();
        cx.spawn(async move |weak, cx| {
            let res = cx
                .background_executor()
                .spawn(async move { run_detailed_arena_from_world(opening, baseline, horizon, None) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                this.state.is_busy_arena = false;
                match res {
                    Ok(detailed) => {
                        let shock = detailed.context.as_ref().map(|run| run.shock).unwrap_or_default();
                        this.state.arena_result = Some(detailed);
                        this.state.status_banner =
                            format!("3 轨 {horizon} 期竞技评测完成 (冲击: {})", shock.label_zh());
                    }
                    Err(e) => {
                        this.state.status_banner = format!("竞技推演异常: {e}");
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn spawn_chaos_job(&mut self, cx: &mut Context<Self>) {
        let lab = &mut self.state.chaos;
        if lab.running {
            return;
        }
        let physics = lab.physics_draft.clone();
        if let Err(error) = physics.validate_physics() {
            lab.error = Some(error);
            return;
        }
        lab.running = true;
        lab.error = None;
        let model = lab.model;
        let engine = (model == ChaosModel::LiveWorld).then(|| self.state.engine.fork());
        let request = ChaosRequest {
            model,
            physics: Some(physics.clone()),
            ..Default::default()
        };
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { run_chaos_experiment_with_engine(request, engine.as_ref()) })
                .await;
            let _ = weak.update(cx, |this, cx| {
                let lab = &mut this.state.chaos;
                lab.running = false;
                match result {
                    Ok(result) => lab.result = Some((model, physics, result)),
                    Err(error) => lab.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn spawn_meso_job(&mut self, cx: &mut Context<Self>) {
        let lab = &mut self.state.meso;
        if lab.running {
            return;
        }
        lab.running = true;
        lab.error = None;
        let mut request = lab.request.clone();
        request.seed = self.state.world_seed;
        let context = request
            .use_world_context
            .then(|| MesoContext::from(&self.state.engine.state));
        cx.spawn(async move |weak, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    run_meso_experiment_with_context(&request, context.as_ref(), |_| true)
                        .and_then(MesoReport::from_result)
                })
                .await;
            let _ = weak.update(cx, |this, cx| {
                let lab = &mut this.state.meso;
                lab.running = false;
                match result {
                    Ok(report) => {
                        lab.selected_event = report
                            .events
                            .iter()
                            .position(|event| {
                                matches!(event.kind.as_str(), "CreditTightened" | "BankImpaired")
                            })
                            .unwrap_or(0);
                        lab.event_page = lab.selected_event / MESO_EVENT_PAGE_SIZE;
                        lab.result = Some(report);
                    }
                    Err(error) => lab.error = Some(error),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn dispatch_action(&mut self, action: UiAction, win: &mut Window, cx: &mut Context<Self>) {
        match action {
            UiAction::SelectTab(tab) => {
                self.state.active_tab = tab;
            }
            UiAction::LoadPhysicsPreset(preset) => {
                let mut physics = preset.physics();
                for (spec, slider) in PHYSICS_SLIDERS.into_iter().zip(&self.sliders.world_physics) {
                    let value = *(spec.field)(&mut physics) as f32;
                    slider.update(cx, |slider, cx| slider.set_value(value, win, cx));
                }
                self.state.chaos.physics_draft = physics;
            }
            UiAction::EditPhysics(edit) => edit(&mut self.state.chaos.physics_draft),
            UiAction::ApplyPhysics => {
                match self
                    .state
                    .set_world_physics(self.state.chaos.physics_draft.clone())
                {
                    Ok(_) => self.state.status_banner = "世界物理已应用至主模拟与 POMDP".into(),
                    Err(error) => self.state.chaos.error = Some(error),
                }
            }
            UiAction::SelectChaosModel(model) => self.state.chaos.model = model,
            UiAction::RunChaos => self.spawn_chaos_job(cx),
            UiAction::SelectMesoMode(mode) => self.state.meso.request.mode = mode,
            UiAction::ToggleMesoContext => {
                self.state.meso.request.use_world_context =
                    !self.state.meso.request.use_world_context
            }
            UiAction::RunMeso => self.spawn_meso_job(cx),
            UiAction::SelectMesoEvent(index) => {
                self.state.meso.selected_event = index;
                self.state.meso.event_page = index / MESO_EVENT_PAGE_SIZE;
            }
            UiAction::SetMesoEventPage(page) => self.state.meso.event_page = page,
            UiAction::TogglePlay => {
                self.state.is_playing = !self.state.is_playing;
                if self.state.is_playing {
                    self.spawn_playback_loop(cx);
                }
            }
            UiAction::ToggleSpeed => {
                self.state.play_speed = if self.state.play_speed == 1 { 4 } else { 1 };
            }
            UiAction::StepOne => {
                self.state.step_ticks(1);
                self.sliders.replay_scrubber.update(cx, |st, cx| {
                    st.set_value((self.state.replay_tick_idx + 1) as f32, win, cx)
                });
            }
            UiAction::StepTwelve => {
                self.state.step_ticks(12);
                self.sliders.replay_scrubber.update(cx, |st, cx| {
                    st.set_value((self.state.replay_tick_idx + 1) as f32, win, cx)
                });
            }
            UiAction::ResetWorld(seed) => {
                self.state.reset_world(seed);
                self.sync_all_sliders(win, cx);
            }
            UiAction::TriggerShock(shock) => {
                let dur = if shock == sim_core::ExogenousShock::None {
                    0
                } else {
                    10
                };
                self.state.engine.trigger_shock(shock, dur);
                self.state.status_banner = if dur == 0 {
                    "已清除外部压力冲击，恢复常态演化".into()
                } else {
                    format!(
                        "已注入 [{}] 压力冲击 (持续 {dur} 期) · 点击 +1/+12 月或自动播放观察传导",
                        shock.label_zh()
                    )
                };
            }
            UiAction::ApplyAnchor(anchor) => {
                self.state.draft_policy = anchor.build_policy();
                self.sync_all_sliders(win, cx);
                self.state.status_banner =
                    format!("已平滑投影 24D 连续原语至 [{}] 参考坐标", anchor.label_zh());
            }
            UiAction::SelectDrawer(cat) => {
                self.state.drawer_category = cat;
            }
            UiAction::SelectLedgerTab(lt) => {
                self.state.ledger_tab = lt;
            }
            UiAction::SelectSector(s) => {
                self.state.selected_sector = s.min(NUM_SECTORS - 1);
                self.sync_sector_sliders(win, cx);
            }
            UiAction::SelectRegion(r) => {
                self.state.selected_region = r;
            }
            UiAction::SelectTimeframe(tf) => {
                self.state.timeframe = tf;
            }
            UiAction::SelectChartMode(mode) => {
                self.state.chart_mode = mode;
            }
            UiAction::SelectOscillator(osc) => {
                self.state.oscillator = osc;
            }
            UiAction::DispatchAuditSelected => {
                let s = self.state.selected_sector;
                let msg = self.state.pomdp.dispatch_audit(s, 0.80);
                self.state.last_audit_msg = Some(msg.clone());
                self.state.status_banner = msg;
            }
            UiAction::IssueGuidance(target) => {
                self.state.engine.issue_forward_guidance(target);
                self.state.pomdp.issue_forward_guidance(target);
                self.state.status_banner = format!(
                    "已发布央行前瞻指引: 承诺月度通胀目标 {:+.2}% (失信将非对称削弱政策公信力)",
                    target * 100.0
                );
            }
            UiAction::WriteStrategicMemo => {
                let tick = self.state.engine.state.tick;
                let note = format!(
                    "T{}: α={:.0}%, cent={:.0}%, shock={}",
                    tick,
                    self.state.draft_policy.mean_admin_price() * 100.0,
                    self.state.draft_policy.centralization_degree * 100.0,
                    self.state.engine.state.active_shock.label_zh()
                );
                self.state.pomdp.write_memo(note.clone());
                self.state.status_banner = format!("已记录跨期备忘录: {note}");
            }
            UiAction::ToggleAblation(key) => {
                let ab = &mut self.state.engine.ablation;
                match key {
                    "reform_costs" => ab.enable_reform_costs = !ab.enable_reform_costs,
                    "wage_rigidity" => {
                        ab.enable_downward_wage_rigidity = !ab.enable_downward_wage_rigidity
                    }
                    "endog_credit" => {
                        ab.enable_endogenous_bank_credit = !ab.enable_endogenous_bank_credit
                    }
                    "dem_tfp" => {
                        ab.enable_workplace_democracy_tfp = !ab.enable_workplace_democracy_tfp
                    }
                    "trpf" => ab.enable_capital_deepening_trpf = !ab.enable_capital_deepening_trpf,
                    "finance" => ab.enable_financial_accelerator = !ab.enable_financial_accelerator,
                    "demographics" => ab.enable_demographics = !ab.enable_demographics,
                    "ecology" => ab.enable_ecology = !ab.enable_ecology,
                    "politics" => ab.enable_politics = !ab.enable_politics,
                    _ => {}
                }
            }
            UiAction::RunPilotSandbox => {
                let s = self.state.selected_sector;
                let mut pilot_pol = self.state.draft_policy.clone();
                pilot_pol.admin_price_weight[s] =
                    (pilot_pol.admin_price_weight[s] * 0.5).clamp(0.0, 1.0);
                pilot_pol.telemetry_investment =
                    (pilot_pol.telemetry_investment + 0.015).clamp(0.0, 0.08);
                match self.state.pomdp.launch_pilot_experiment(s, pilot_pol, 6) {
                    Ok(rep) => {
                        self.state.last_audit_msg = Some(format!(
                            "试点 [{}] 6 期均测: GDP {:.2} · 短缺 {:.2}%",
                            rep.sector_name_zh,
                            rep.mean_observed_gdp,
                            rep.mean_observed_shortage * 100.0
                        ));
                        self.state.last_pilot = Some(rep);
                    }
                    Err(e) => {
                        self.state.status_banner = format!("试点运行失败: {e}");
                    }
                }
            }
            UiAction::SetArenaHorizon(h) => {
                self.state.arena_horizon = h;
            }
            UiAction::RunDetailedArena => {
                let h = self.state.arena_horizon;
                self.spawn_arena_job(h, cx);
            }
            UiAction::SelectLlmModel(m) => {
                self.state.llm_model_id = m;
            }
            UiAction::ProbeLlmDecision => {
                let Some(obs) = self.state.latest_obs.clone() else {
                    return;
                };
                let pol = self.state.draft_policy.clone();
                let model = self.state.llm_model_id;
                let handle = self.tokio_rt.handle().clone();
                self.state.is_busy_llm = true;
                self.state.llm_log = format!("正在通过 genai 0.7.5 调用 {model}...");
                cx.spawn(async move |weak, cx| {
                    let result = cx
                        .background_executor()
                        .spawn(async move {
                            handle.block_on(async move {
                                let alloc =
                                    GenAiAllocator::new(model).map_err(|e| e.to_string())?;
                                alloc.decide(&obs, &pol).await.map_err(|e| e.to_string())
                            })
                        })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        this.state.is_busy_llm = false;
                        match result {
                            Ok(tool_call) => {
                                this.state.llm_log = format!("{model} 决策校验通过: {tool_call:?}");
                                if let Ok(v) = this.state.pomdp.execute_mcp_tool(tool_call) {
                                    this.state.status_banner = format!("MCP Tool 执行返回: {}", v);
                                }
                            }
                            Err(err) => {
                                this.state.llm_log = format!(
                                    "{model} 未拿到远端响应 (请检查 API Key 环境变量): {err}"
                                );
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            UiAction::SelectSqlPreset(sp) => {
                self.state.sql_preset = sp;
            }
            UiAction::ExportAndRunSql => {
                let reports = self.state.report_history.clone();
                let tick = self.state.engine.state.tick;
                let seed = self.state.world_seed;
                let sql = self.state.sql_preset.sql().to_string();
                let handle = self.tokio_rt.handle().clone();
                self.state.status_banner =
                    "正在写入 Parquet 60 并运行 DataFusion 56 SQL 查询...".into();
                cx.spawn(async move |weak, cx| {
                    let res = cx
                        .background_executor()
                        .spawn(async move {
                            handle.block_on(async move {
                                let dir = std::env::temp_dir().join("socio_sim_lake");
                                let store = DataLakeStore::open(&dir).map_err(|e| e.to_string())?;
                                let run_id = format!("interactive_t{tick}_s{seed}");
                                let path = store
                                    .write_run_parquet(&run_id, "Workbench", seed, &reports)
                                    .map_err(|e| e.to_string())?;
                                let table = store
                                    .query_run_table_preview(&run_id, &sql, 8)
                                    .await
                                    .map_err(|e| e.to_string())?;
                                Ok::<_, String>((path, table))
                            })
                        })
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        match res {
                            Ok((path, table)) => {
                                this.state.sql_preview = Some(table);
                                this.state.status_banner =
                                    format!("Parquet 60 + SQL 已完成: {}", path.display());
                            }
                            Err(e) => {
                                this.state.status_banner = format!("DataFusion SQL 错误: {e}");
                            }
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            UiAction::ToggleTheme => {
                self.state.theme = self.state.theme.toggle();
                let gm = match self.state.theme {
                    ThemeMode::ObsidianCommand => GpuiThemeMode::Dark,
                    ThemeMode::SwissDaylight => GpuiThemeMode::Light,
                };
                GpuiTheme::change(gm, Some(win), cx);
            }
        }
        cx.notify();
    }
}

impl Render for SocioSimRootView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pal = self.state.theme.palette();
        let active_tab = self.state.active_tab;
        let tick = self.state.engine.state.tick;

        let weak = cx.entity().downgrade();
        let view_action = move |action: UiAction, win: &mut Window, cx: &mut App| {
            let _ = weak.update(cx, |this, cx| {
                this.dispatch_action(action, win, cx);
            });
        };

        let body = match active_tab {
            WorkspaceTab::GrandCockpit => view_cockpit::render_cockpit(
                pal,
                &self.state,
                CockpitSliders {
                    admin_price: &self.sliders.admin_price,
                    rationing: &self.sliders.rationing,
                    price_band: &self.sliders.price_band,
                    sector_alpha: &self.sliders.sector_alpha,
                    sector_rho: &self.sliders.sector_rho,
                    sector_bailout: &self.sliders.sector_bailout,
                    workplace_dem: &self.sliders.workplace_dem,
                    centralization: &self.sliders.centralization,
                    share_labor: &self.sliders.share_labor,
                    bailout_global: &self.sliders.bailout_global,
                    income_tax: &self.sliders.income_tax,
                    corp_tax: &self.sliders.corp_tax,
                    public_inv: &self.sliders.public_inv,
                    welfare: &self.sliders.welfare,
                    carbon_tax: &self.sliders.carbon_tax,
                    interest_rate: &self.sliders.interest_rate,
                    stock_openness: &self.sliders.stock_openness,
                    telemetry: &self.sliders.telemetry,
                    audit_prob: &self.sliders.audit_prob,
                    ratchet_coeff: &self.sliders.ratchet_coeff,
                },
                view_action.clone(),
            ),
            WorkspaceTab::MacroTerminal => {
                view_terminal::render_terminal(pal, &self.state, view_action.clone())
            }
            WorkspaceTab::SpatialLab => {
                let (regions, corridors) = gpu_map::snapshot_spatial_topology(
                    &self.state.engine.spatial,
                    self.state
                        .report_history
                        .last()
                        .map_or(24.0, |r| r.physical_freight_index),
                    self.state.draft_policy.centralization_degree,
                );
                view_spatial_lab::render_spatial_lab(
                    pal,
                    &self.state,
                    &regions,
                    &corridors,
                    view_action.clone(),
                )
            }
            WorkspaceTab::ArenaReplay => view_arena_replay::render_arena_replay(
                pal,
                &self.state,
                &self.sliders.replay_scrubber,
                view_action.clone(),
            ),
            WorkspaceTab::ChaosLab => view_chaos::render_chaos(
                pal,
                &self.state,
                &self.sliders.world_physics,
                view_action.clone(),
            ),
            WorkspaceTab::MesoContagion => view_contagion::render_contagion(
                pal,
                &self.state,
                &self.sliders.meso_severity,
                &self.sliders.meso_steps,
                view_action.clone(),
            ),
        };

        let tab_bar = TabBar::new("main_workspace_tabs")
            .segmented()
            .selected_index(active_tab.index())
            .children(
                WorkspaceTab::ALL
                    .iter()
                    .map(|t| Tab::new().label(t.label_zh())),
            )
            .on_click({
                let act = view_action.clone();
                move |idx, win, cx| {
                    act(UiAction::SelectTab(WorkspaceTab::from_index(*idx)), win, cx);
                }
            });

        let top_bar = h_flex()
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap_2()
            .px_5()
            .py_2p5()
            .bg(pal.col(pal.chrome))
            .border_b_1()
            .border_color(pal.col(pal.brass_border))
            .child(
                h_flex()
                    .items_center()
                    .gap_4()
                    .child(
                        div()
                            .text_sm()
                            .font_semibold()
                            .text_color(pal.col(pal.brass_accent))
                            .child("SOCIOSIM NATIVE"),
                    )
                    .child(tab_bar),
            )
            .child(
                h_flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_sm()
                            .bg(pal.col(pal.inset))
                            .border_1()
                            .border_color(pal.col(pal.hairline))
                            .text_xs()
                            .font_semibold()
                            .text_color(pal.col(pal.brass_accent))
                            .child(format!("T{tick:03}")),
                    )
                    .child(
                        Button::new("play_pause")
                            .small()
                            .secondary()
                            .label(if self.state.is_playing {
                                "暂停推演"
                            } else {
                                "自动推演"
                            })
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.dispatch_action(UiAction::TogglePlay, w, cx);
                            })),
                    )
                    .child(
                        Button::new("play_speed")
                            .small()
                            .ghost()
                            .label(format!("{}x", self.state.play_speed))
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.dispatch_action(UiAction::ToggleSpeed, w, cx);
                            })),
                    )
                    .child(
                        Button::new("step_1")
                            .small()
                            .secondary()
                            .label("+1 月")
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.dispatch_action(UiAction::StepOne, w, cx);
                            })),
                    )
                    .child(
                        Button::new("step_12")
                            .small()
                            .primary()
                            .label("+12 月")
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.dispatch_action(UiAction::StepTwelve, w, cx);
                            })),
                    )
                    .child(
                        Button::new("toggle_theme")
                            .small()
                            .ghost()
                            .label(self.state.theme.label_zh())
                            .on_click(cx.listener(|this, _, w, cx| {
                                this.dispatch_action(UiAction::ToggleTheme, w, cx);
                            })),
                    ),
            );

        let footer = h_flex()
            .items_center()
            .justify_between()
            .px_5()
            .py_1p5()
            .bg(pal.col(pal.chrome))
            .border_t_1()
            .border_color(pal.col(pal.hairline))
            .child(
                div()
                    .text_xs()
                    .text_color(pal.col(pal.ink_secondary))
                    .child(self.state.status_banner.clone()),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(pal.col(pal.ink_muted))
                    .child("2026 Full Native Rust · GPUI Kit 0.11 + GPUI Fast 0.1.19 + wgpu 30"),
            );

        v_flex()
            .size_full()
            .bg(pal.col(pal.paper))
            .text_color(pal.col(pal.ink_primary))
            .child(top_bar)
            .child(div().flex_1().min_h(px(0.)).p_4().child(body))
            .child(footer)
    }
}

fn main() {
    let rt = tokio::runtime::Runtime::new().expect("tokio runtime");
    let gpu = rt.block_on(gpu_map::probe_wgpu_adapter());

    let smoke_mode =
        std::env::args().any(|a| a == "--smoke") || std::env::var("SOCIO_SIM_SMOKE").is_ok();
    if smoke_mode {
        let state = AppState::new(gpu.clone());
        let (mkt, ogas) = run_market_vs_ogas_arena(42, 60, AblationConfig::default())
            .expect("Baseline arena must succeed");
        let first_obs = state.latest_obs.as_ref().expect("obs");
        println!(
            "SocioSim Native (GPUI Kit 0.11 / wgpu 30 [{} - {}, shader_ok={}]) ready.",
            gpu.adapter_name, gpu.backend_label, gpu.shader_validated
        );
        println!(
            "Tick {} POMDP Observation | Reported GDP={:.2} | Credibility={:.1}% | ForensicGap={:.2}%",
            first_obs.tick,
            first_obs.reported_nominal_gdp,
            first_obs.policy_credibility * 100.0,
            first_obs.physical_forensic_gap * 100.0
        );
        println!(
            "60-Tick Arena | Market GDP={:.2} (Shortage={:.2}%) vs OGAS GDP={:.2} (Shortage={:.2}%)",
            mkt.mean_real_gdp,
            mkt.mean_shortage_ratio * 100.0,
            ogas.mean_real_gdp,
            ogas.mean_shortage_ratio * 100.0
        );
        return;
    }

    gpui_kit::application().run(move |cx| {
        gpui_kit::init(cx);
        GpuiTheme::change(GpuiThemeMode::Dark, None, cx);
        let gpu_clone = gpu.clone();
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1480.), px(920.)),
                    cx,
                ))),
                titlebar: Some(TitlebarOptions {
                    title: Some("SocioSim Native — Pure Rust 2026".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(|cx| SocioSimRootView::new(gpu_clone, rt, cx)),
        )
        .expect("failed to open SocioSim Native GPUI window");
    });
}
