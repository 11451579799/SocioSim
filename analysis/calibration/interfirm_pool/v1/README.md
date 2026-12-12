# §13 跨企业现金池 v1

每月先从借入方当月工资以上的期初存款归还上月本金。每笔还款取未偿本金与借入方剩余还款预算的较小值，依借出方、借入方部门索引升序处理。

还款后，对每个部门计算 `surplus = max(0, deposits − wages)`、`gap = max(0, wages − deposits)`。当月新放款总额为 `min(floor(share × Σsurplus), Σgap)`。按盈余分配各借出方的可池化额度，按缺口分配各借入方的实际收款额，整数余数按部门索引分配，再按索引配对划转。银行接续融资以划转后的剩余工资缺口为准。开启信贷需求锚时，池子已覆盖的工资计入当月信贷需求下限的已满足部分。银行存量上限仍以银行贷款为基数计算。

每笔划款使借出方存款减少、借入方存款增加，并在同一单元 `interfirm_loans[lender][borrower]` 登记等额应收与应付。还款做反向存款划转并冲减本金。池子零利息、无到期日。份额设为 0 时暂停新放款及还款，已登记本金继续留账。

## 三档结果

三档均从 `reality_anchored`、seed 42 独立起跑，各 20,000 月。末 4,000 月取算术均值，CPI 年化为月通胀率乘 12，比率以月名义 GDP 乘 12 为分母。私债为银行企业贷款加池子应付本金。银行新增取工资融资前后的银行贷款账面差额，时点早于银行还款与核销。替代占比与关闭档的同月银行新增额比较，仅在关闭档新增为正的月份计算，汇总表记录覆盖月数。

| share | 失业率 | 工资份额 | CPI 年化 | 私债/GDP | 银行贷款/GDP | 池子存量/GDP | 银行新增替代 | 累计银行新增（微单位） |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 0 | 6.7675% | 55.6585% | 0% | 100.9768% | 100.9768% | 0% | 0% | 2,941,074,947 |
| 0.5 | 1.6891% | 56.1850% | 0% | 481.3906% | 7.5742% | 473.8164% | 100% | 35,554,358 |
| 1 | 1.6891% | 56.1850% | 0% | 481.4313% | 7.5743% | 473.8571% | 100% | 35,559,711 |

替代占比覆盖末窗 89 个关闭档新增为正的月份。三档各有 20,000 条 SFC 和池账检查，精确最大绝对残差均为 0。

G5 未达。半开与全开分别填满各自全部 18,709 个工资缺口月，末窗银行新增均为 0。全开档比关闭档少发放 98.7909%，但累计银行新增比半开档多 5,353 微单位。两档各有 933 个银行新增为正的月份，最后一次均在第 1,720 月。工资缺口已经饱和，两档剩余银行新增来自信贷锚的额外融资。

默认档 FNV-1a 64 复算为 `legacy=7ae558af6628b605`、`keynesian_sfc=9bee46bca6c4a8a2`，每条 20,000 月的 SFC 残差均为 0。

完整精度见 [summary.csv](summary.csv)。从[原始数据归档](../../../MANIFEST.md)恢复的 `pool_ledger_audit.csv` 以 i128 微单位记录本金、划转、还款、应收、应付及 SFC 残差。关闭档跳过池子计算，故池子可用额和池前工资缺口栏以 0 填充。

`cargo test -p sim-core --offline -j1` 为 67 passed、0 failed。前端类型检查退出 0。独立的 debug 与 release build 均在 `zerocopy` 构建脚本启动编译器时报 `0xc0000142`。Release example 编译成功，输出完整 CSV 后按 G5 判定退出 1。

## 复现

在项目根目录执行以下命令。

```bat
set VSLANG=1033
cargo build -p sim-core --offline
cargo test -p sim-core --offline -j1
cargo run --release -p sim-core --example interfirm_pool_v1 --offline
cargo run -q --release -p sim-core --example preset_suite_longrun --offline -- target/round14_legacy.csv legacy 42
cargo run -q --release -p sim-core --example preset_suite_longrun --offline -- target/round14_keynesian.csv keynesian_sfc 42
```

在 `frontend` 运行 `npx.cmd --no-install tsc --noEmit`。

## 证据范围

三档只覆盖一个种子和一套结构基座。横跨 20,000 月的新增贷款差同时受轨迹反馈影响。多种子稳健性、外部数据校准及福利效应均待检验。
