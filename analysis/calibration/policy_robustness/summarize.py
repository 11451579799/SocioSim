"""Summarize paired trajectories without pooling repeated seeds as independent draws."""

import csv
import itertools
import json
from collections import defaultdict
from pathlib import Path
from statistics import mean, median
import sys


PHASES = {"month_1": slice(0, 1), "months_1_6": slice(0, 6),
          "months_7_24": slice(6, 24), "months_1_24": slice(0, 24)}
SCENARIOS = {
    "unconstrained": "无附加冲击",
    "order_shortfall": "企业订单不足",
    "bank_capital": "银行缺资本",
    "input_shortage": "工厂缺原料",
}
STRATEGIES = ("unchanged", "rate_cut", "transfer", "both")
LABELS = dict(zip(STRATEGIES, ("原政策", "降息", "转移支付", "降息＋转移")))
TOLERANCE = 0.05


def average(rows, key):
    return mean(row[key] for row in rows)


def pct(numerator, denominator):
    return 100 * (numerator / denominator - 1)


def effect(policy, baseline):
    def delta(key, aggregate=average):
        return aggregate(policy, key) - aggregate(baseline, key)

    def end(rows, key):
        return rows[-1][key]

    def peak(rows, key):
        return max(row[key] for row in rows)

    def total(rows, key):
        return sum(row[key] for row in rows)

    gdp = pct(average(policy, "real_gdp"), average(baseline, "real_gdp"))
    employment = 100 * delta("employment")
    shortage = 100 * delta("shortage")
    public = 100 * delta("public_debt")
    private = 100 * delta("private_debt")
    peak_public = 100 * delta("public_debt", peak)
    peak_private = 100 * delta("private_debt", peak)
    return {
        "gdp_pct": gdp,
        "employment_pp": employment,
        "shortage_pp": shortage,
        "cpi_end_pct": pct(end(policy, "cpi"), end(baseline, "cpi")),
        "public_debt_mean_pp": public,
        "private_debt_mean_pp": private,
        "public_debt_end_pp": 100 * delta("public_debt", end),
        "private_debt_end_pp": 100 * delta("private_debt", end),
        "public_debt_peak_pp": peak_public,
        "private_debt_peak_pp": peak_private,
        "lending_rate_bp": 10000 * delta("lending_rate"),
        "real_originations": delta("real_originations", total),
        "real_firm_interest_saved": -delta("real_interest_paid", total),
        "real_high_mpc_deposits": delta("real_high_mpc_deposits", end),
        "real_low_mpc_deposits": delta("real_low_mpc_deposits", end),
        "real_firm_deposits": delta("real_firm_deposits", end),
        "real_bank_equity": delta("real_bank_equity", end),
        "real_gov_bonds": delta("real_gov_bonds", end),
        "real_firm_principal": delta("real_firm_principal", end),
        "thin_employer_hours_pp": 100 * delta("thin_employer_hours"),
        "typical_employer_hours_pp": 100 * delta("typical_employer_hours"),
        "liquid_employer_hours_pp": 100 * delta("liquid_employer_hours"),
        "employer_exits": delta("employer_exits", total),
        "score": gdp + employment - shortage - 0.1 * (max(public, 0) + max(private, 0)),
        "guardrail": (gdp >= -5 and employment >= -2 and shortage <= 2
                      and peak_public <= 10 and peak_private <= 10),
    }


def sign_counts(values):
    positive = sum(value > TOLERANCE for value in values)
    negative = sum(value < -TOLERANCE for value in values)
    return {"positive": positive, "within_band": len(values) - positive - negative,
            "negative": negative}


def distribution(values):
    return {"minimum": min(values), "median": median(values), "maximum": max(values),
            **sign_counts(values)}


def supported(counts, quorum):
    return next((result for result, count in counts.items() if count >= quorum), "mixed")


def write_csv(path, rows):
    if rows:
        with path.open("w", encoding="utf-8", newline="") as file:
            writer = csv.DictWriter(file, rows[0], lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)


def binding_evidence(case, baseline, reference):
    early = PHASES["months_1_6"]
    base, norm = baseline[early], reference[early]
    orders = pct(average(base, "orders"), average(norm, "orders"))
    bottleneck = 100 * (average(base, "bottleneck") - average(norm, "bottleneck"))
    months = sum(row["bank_capital_binding"] for row in base)
    hard_tests = {"order_shortfall": orders <= -1.0, "input_shortage": bottleneck <= -0.5,
                  "bank_capital": months >= 1, "unconstrained": True}
    return {"orders_pct": orders, "capacity_factor_pp": bottleneck, "car_binding_months": months,
            "opening_car_pct": 100 * base[0]["opening_car"], "opening_lcr_pct": 100 * base[0]["opening_lcr"],
            "min_bank_origination_capacity": min(row["bank_capacity"] for row in base),
            "min_borrower_headroom": min(row["borrower_headroom"] for row in base),
            "verified": hard_tests[case]}


def collect(source):
    pairs, diagnostics, count = defaultdict(dict), defaultdict(dict), 0
    with (source / "runs.jsonl").open(encoding="utf-8") as file:
        for line in file:
            run = json.loads(line)
            seed, profile = run["seed"], run["profile"]
            normal_case = next(case for case in run["cases"] if case["case"] == "unconstrained")
            normal = normal_case["paths"][0]["months"]
            for case in run["cases"]:
                name, anchor = case["case"], case["anchor"]
                baseline = case["paths"][0]["months"]
                if name in SCENARIOS:
                    diagnostics[name, profile][seed] = {
                        **binding_evidence(name, baseline, normal),
                        "bank_loss_raw": case["bank_loss_raw"],
                        "bank_loss_pct_opening_annual_gdp": case["bank_loss_pct_opening_annual_gdp"],
                        "liquidity_support_raw": case["liquidity_support_raw"],
                    }
                for path in case["paths"]:
                    months = path["months"]
                    count += len(months)
                    for phase, period in PHASES.items():
                        pairs[name, anchor, profile, path["strategy"], phase][seed] = effect(
                            months[period], baseline[period]
                        )
    return pairs, diagnostics, count


def ranking(pairs, seeds, profiles):
    rows, gates = [], []
    quorum = (3 * len(seeds) + 3) // 4
    for anchor, (left, right), metric in itertools.product(
        ("native", "rebased"), itertools.combinations(STRATEGIES, 2), ("score", "gdp_pct", "employment_pp")
    ):
        observed = []
        for event, profile in itertools.product(("2008", "2020"), profiles):
            a = pairs[event, anchor, profile, left, "months_1_24"]
            b = pairs[event, anchor, profile, right, "months_1_24"]
            values = [b[seed][metric] - a[seed][metric] for seed in seeds]
            stats = distribution(values)
            direction = supported(sign_counts(values), quorum)
            rows.append({"anchor": anchor, "event": event, "profile": profile, "left": left, "right": right,
                         "metric": metric, "n_seeds": len(seeds), "direction": direction, **stats})
            observed.append(direction)
        gate = observed[0] if len(set(observed)) == 1 else "mixed"
        gates.append({"anchor": anchor, "left": left, "right": right, "metric": metric, "direction": gate})
    return rows, gates


def conditions(pairs, diagnostics, seeds, profiles):
    rows, tests, interactions = [], [], []
    for case, profile in itertools.product(SCENARIOS, profiles):
        audited = diagnostics[case, profile]
        tests.extend({"case": case, "profile": profile, "seed": seed, **audited[seed]} for seed in seeds)
        for phase in PHASES:
            key = (case, "rebased", profile, "rate_cut", phase)
            sample = pairs[key]
            stats = {metric: median(sample[seed][metric] for seed in seeds)
                     for metric in sample[seeds[0]] if metric != "guardrail"}
            rows.append({"case": case, "profile": profile, "phase": phase, "n_seeds": len(seeds),
                         "guardrail_passes": sum(sample[seed]["guardrail"] for seed in seeds), **stats})
    for (left, right), profile, phase, metric in itertools.product(
        itertools.combinations(tuple(SCENARIOS)[1:], 2), profiles, ("months_1_6", "months_7_24"),
        ("gdp_pct", "employment_pp"),
    ):
        a = pairs[left, "rebased", profile, "rate_cut", phase]
        b = pairs[right, "rebased", profile, "rate_cut", phase]
        values = [b[seed][metric] - a[seed][metric] for seed in seeds]
        interactions.append({"left": left, "right": right, "profile": profile, "phase": phase,
                             "metric": metric, "n_seeds": len(seeds), **distribution(values)})
    return rows, tests, interactions


def table(headers, rows):
    lines = [headers, ["---"] * len(headers), *rows]
    return "\n".join("| " + " | ".join(map(str, row)) + " |" for row in lines)


def num(value):
    return "0" if abs(value) < 0.00005 else f"{value:+.4f}"


def report(manifest, pairs, diagnostics, condition_rows, interactions, rank_gates):
    seeds = manifest["seeds"]
    profiles = range(len(manifest["profiles"]))
    n = len(seeds) * len(profiles)
    lines = [
        "# 多种子政策对照结果",
        f"基座 `{manifest['suite']}`，每个场景 {len(seeds)} 个种子 × {len(profiles)} 个参数格。"
        f"逐月账本检查 {manifest['monthly_sfc_checks']:,} 次，最大原始残差 {manifest['max_abs_sfc_raw']}。",
        "## 金融事件中的方向与排序",
    ]
    rows = []
    events = ("2008", "2020") if manifest["historical_inputs"] else ()
    for anchor, event, strategy in itertools.product(("native", "rebased"), events, STRATEGIES[1:]):
        full = [pairs[event, anchor, profile, strategy, "months_1_24"][seed]
                for profile, seed in itertools.product(profiles, seeds)]
        near = [pairs[event, anchor, profile, strategy, "months_1_6"][seed]
                for profile, seed in itertools.product(profiles, seeds)]
        scores = [row["score"] for row in full]
        rows.append([anchor, event, LABELS[strategy], num(median(row["lending_rate_bp"] for row in near)),
                     num(median(row["gdp_pct"] for row in full)), num(median(row["employment_pp"] for row in full)),
                     f"{num(min(scores))} / {num(median(scores))} / {num(max(scores))}",
                     f"{sum(row['guardrail'] for row in full)}/{len(full)}"])
    if rows:
        lines += ["每一行汇总重复使用同一组种子的九格结果。数量表示样本覆盖，不能作为独立的历史检验数。",
                  table(["价格锚", "事件", "政策", "前六月贷款利率差（bp）", "GDP 差（%）", "就业差（pp）",
                         "24 月评分（最小 / 中位 / 最大）", "守门条件"], rows)]
        direction = {"positive": "右侧较高", "negative": "左侧较高", "within_band": "差异在带内", "mixed": "未稳定"}
        lines.append(table(["价格锚", "左侧", "右侧", "评分", "GDP", "就业"], [
            [anchor, LABELS[left], LABELS[right], *[
                direction[next(gate["direction"] for gate in rank_gates
                               if (gate["anchor"], gate["left"], gate["right"], gate["metric"]) == (anchor, left, right, metric))]
                for metric in ("score", "gdp_pct", "employment_pp")
            ]] for anchor, (left, right) in itertools.product(("native", "rebased"), itertools.combinations(STRATEGIES, 2))
        ]))
    else:
        lines.append("本次运行只包含三种约束试验。")

    lines += ["## 同等降息与三种约束", "条件验证按原政策分支核对。实际贷款利率包含价格锚反馈。"]
    rows = []
    for key, label in SCENARIOS.items():
        audited = [diagnostics[key, profile][seed] for profile, seed in itertools.product(profiles, seeds)]
        rows.append([label, f"{sum(row['verified'] for row in audited)}/{n}" if key != "unconstrained" else "对照",
                     num(median(row["orders_pct"] for row in audited)),
                     num(median(row["capacity_factor_pp"] for row in audited)),
                     median(row["car_binding_months"] for row in audited),
                     num(median(row["opening_car_pct"] for row in audited)),
                     num(median(row["opening_lcr_pct"] for row in audited))])
    lines.append(table(["情景", "约束出现", "订单差（%）", "供应链有效产能差（pp）", "CAR 约束月数",
                        "期初 CAR（%）", "期初 LCR（%）"], rows))
    losses = [diagnostics["bank_capital", profile][seed]["bank_loss_pct_opening_annual_gdp"]
              for profile, seed in itertools.product(profiles, seeds)]
    lines.append(f"银行初始资本损失的中位数相当于期初年化名义 GDP 的 {median(losses):.2f}%。"
                 "资本损失量级由模拟初始银行资产负债表和目标 CAR 决定，代表人为压力测试。")
    lines.append("下表为中心参数十二种子的中位数。存款、银行权益及债务存量按每段期末对照。")
    center = [row for row in condition_rows if row["profile"] == 0 and row["phase"] != "months_1_24"]
    periods = {"month_1": "1", "months_1_6": "1–6", "months_7_24": "7–24"}

    def phase_table(headers, metrics):
        return table(["情景", "月份", *headers], [
            [SCENARIOS[row["case"]], periods[row["phase"]], *[num(row[key]) for key in metrics]]
            for row in center
        ])

    lines.append(phase_table(
        ["贷款利率差（bp）", "GDP（%）", "就业（pp）", "CPI（%）", "公共债务（pp）", "企业贷款（pp）"],
        ["lending_rate_bp", "gdp_pct", "employment_pp", "cpi_end_pct", "public_debt_end_pp", "private_debt_end_pp"],
    ))
    lines.append("企业节省的实付利息对应银行等额减少的利息收入。下表金额为经 CPI 折算的模型货币单位。")
    lines.append(phase_table(
        ["企业节省利息", "新贷差", "银行权益差", "企业存款差", "高 MPC 存款差", "低 MPC 存款差"],
        ["real_firm_interest_saved", "real_originations", "real_bank_equity", "real_firm_deposits",
         "real_high_mpc_deposits", "real_low_mpc_deposits"],
    ))
    lines.append("债务率随当月名义 GDP 变动。第 24 月的实际存量差用于核对负担来自本金变动还是分母变动。")
    lines.append(table(["情景", "公共债券实际余额差", "企业贷款实际本金差", "公共债务率差（pp）", "企业贷款率差（pp）"], [
        [SCENARIOS[row["case"]], *[num(row[key]) for key in (
            "real_gov_bonds", "real_firm_principal", "public_debt_end_pp", "private_debt_end_pp",
        )]] for row in center if row["phase"] == "months_7_24"
    ]))
    rows = []
    for (left, right), phase, metric in itertools.product(
        itertools.combinations(tuple(SCENARIOS)[1:], 2), ("months_1_6", "months_7_24"), ("gdp_pct", "employment_pp"),
    ):
        grid = [row for row in interactions if (row["left"], row["right"], row["phase"], row["metric"])
                == (left, right, phase, metric)]
        directions = [supported({direction: row[direction] for direction in ("positive", "within_band", "negative")},
                                (3 * len(seeds) + 3) // 4) for row in grid]
        labels = {"positive": "右侧效果较高", "negative": "左侧效果较高", "within_band": "差异在带内"}
        central = next(row["median"] for row in grid if row["profile"] == 0)
        rows.append([SCENARIOS[left], SCENARIOS[right], periods[phase],
                     {"gdp_pct": "GDP（%）", "employment_pp": "就业（pp）"}[metric], num(central),
                     labels.get(directions[0], "未稳定") if len(set(directions)) == 1 else "未稳定"])
    lines.append("下表按同种子同参数比较两类约束中的降息效果差，中心中位数以右侧减左侧表示。"
                 "每格至少 9/12 个种子落在同一方向或无实质差异带，且九格一致时，才判为稳定。")
    lines.append(table(["左侧", "右侧", "月份", "指标", "中心效果差", "跨参数判定"], rows))
    ranking_link = "[方向与排序明细](policy_pairwise.csv) · " if events else ""
    lines.append(ranking_link + "[约束核验](constraint_evidence.csv) · "
                 "[分期及主体效果](constraint_effects.csv) · [同种子跨约束效果差](constraint_interactions.csv) · "
                 "[参数与历史输入](manifest.json)")
    return "\n\n".join(lines) + "\n"


def main(source, destination):
    manifest = json.loads((source / "manifest.json").read_text(encoding="utf-8"))
    pairs, diagnostics, count = collect(source)
    seeds, profiles = manifest["seeds"], range(len(manifest["profiles"]))
    assert count + len(seeds) * len(profiles) * manifest["burn_in_months"] == manifest["monthly_sfc_checks"]
    rank_rows, rank_gates = ranking(pairs, seeds, profiles) if manifest["historical_inputs"] else ([], [])
    condition_rows, tests, interactions = conditions(pairs, diagnostics, seeds, profiles)
    destination.mkdir(parents=True, exist_ok=True)
    for name, rows in [("policy_pairwise", rank_rows), ("policy_rank_gates", rank_gates),
                       ("constraint_effects", condition_rows), ("constraint_evidence", tests),
                       ("constraint_interactions", interactions)]:
        write_csv(destination / f"{name}.csv", rows)
    (destination / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    (destination / "results.md").write_text(
        report(manifest, pairs, diagnostics, condition_rows, interactions, rank_gates), encoding="utf-8", newline="\n"
    )


if __name__ == "__main__":
    main(*map(Path, sys.argv[1:]))
