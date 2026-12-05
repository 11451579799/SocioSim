# 投资、贷款口径与到期压力

`candidate_grid.csv` 只使用 1990–2009 年。`candidate_compare.csv` 和 `settled_compare.csv` 使用 seed 1、2、42，比较同一个滞后 NFCI 路径。投资是每季实际付清的固定资本订单除以该季名义 GDP。信贷是季末本金除以季度名义 GDP 的年化值。每窗对季度比率等权平均。代码逐月查账、核对订单交付与资金来源，并对账期限贷本金。

2010–2019 年，历史私人非住宅固定形成占 GDP 的 13.22%，其中知识产权产品占 4.33 个百分点，有形设备和结构合计 8.88%。候选实际支付约 4.00%，与有形参照仍差 4.89 个百分点。模型期初替换资产约为年化 GDP 的 39.45%，历史有形净存量约为 108.33%。模拟折旧约占 GDP 的 3.79%，历史约为 6.93%。模型物理折旧月率 0.8%，资本投入调查覆盖和存量规模仍有差距。市场股权估价沿用原模型的 CPI 替换成本代理。 [BEA 私人非住宅投资](https://fred.stlouisfed.org/data/PNFI) · [BEA 知识产权产品](https://fred.stlouisfed.org/data/Y001RC1Q027SBEA) · [BEA 固定资产账户](https://www.bea.gov/itable/fixed-assets)

候选企业银行贷款为 GDP 的 8.56%，其中资本期限贷约 8.49%，其他银行贷款约 0.06%。Z.1 非金融企业存款机构贷款参照为 10.80%，公司和非公司企业分别贡献 4.65 和 6.15 个百分点。模型合并行业中的商贸金融与公共服务共约 0.86 个百分点，因此给出行业覆盖差异的上界。历史数据按借款方机构部门和贷款工具分类。 [美联储 Z.1 总序列](https://fred.stlouisfed.org/data/BOGZ1FL143168005Q) · [模型与历史分解](candidate_compare.csv)

期限贷按有形资本交付付款。企业目标借款为订单款的 60%，按现金流、抵押品与银行额度核准。工资贷款到期先用工资储备之外的现金还本，续贷只修改本金到期日。未获续贷的逾期余额优先用销售后现金偿还，期间暂停新授信和分红，超过宽限的工资周转本金由银行核销。实物投入、货款、工资和应还本金沿正常结算逐笔过账。 [Kiyotaki 与 Moore，Journal of Political Economy，1997](https://doi.org/10.1086/262072) · [Bernanke、Gertler 与 Gilchrist，Handbook of Macroeconomics](https://www.nber.org/papers/w6455)

`candidate_stress.csv` 的 seed 42 在压力首月显示续贷未获批的本金约为 0.161 模型货币单位，平静路径为 0.000259。资本付款从 7.446 降到 6.028，分红从 47.995 降到 46.670，工资仅从 107.929 降到 107.822，实际投入付款从 73.122 升至 76.248。同一压力关闭抵押折扣时，资本付款为 7.091。三种子压力试验的拖欠由现金解决。单独的银行资本约束测试把 6 单位未续本金核销，银行权益与下一笔实际放款各下降 6 单位。 [逐月试验](candidate_stress.csv) · [银行资本约束测试](../../../crates/sim-core/src/working_credit.rs#L165)

```powershell
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- grid reality_policy_candidate
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- compare reality_policy_candidate
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- stress reality_policy_candidate
```

## 有形资产口径与下单动机

`assets` 对设备和建筑分别使用年末名义净存量、年度折旧和年度固定资本形成，统一除以同年名义 GDP。年度 GDP 和形成由四季 SAAR 各除以 4 后相加。BEA 折旧是维护存量所需更新支出的参照。总形成减折旧是净形成。模拟按原供应配方估计期末资产价值，建筑部门供货记入建筑代理，其余供货记入设备组合。由于模型使用单一生产性存量和统一月折旧率，模型列属于供应配方估值。 [BEA 固定资产账户](https://www.bea.gov/itable/fixed-assets) · [冻结数据及序列说明](../reality_anchors/v1/README.md)

2010–2019 年年比率均值，模拟取 seed 1、2、42，单位为 GDP 百分比。

| 有形资产 | BEA 年末存量 | 模型年末存量 | BEA 折旧 | 模型折旧 | 模型更新付款 | 模型扩产付款 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 设备 | 34.69 | 26.06 | 4.69 | 2.49 | 2.47 | 0.16 |
| 建筑 | 73.64 | 13.58 | 2.24 | 1.30 | 1.29 | 0.08 |

模型约下单 4.00% GDP，付款约 4.00% GDP，扩产仅占其中约 0.24 个百分点。`order-drivers` 显示各部门的平均月下单率约为 0.84%–0.87%，月折旧率为 0.80%。产能利用率低于常态压低意愿，经营回报、权益估值和外部融资溢价信号在各部门的净效应各有不同。低名义存量会直接压低按存量比例下单的规模。建筑的代理存量差距最大。按表中均值计算，BEA 设备和建筑年折旧分别约为年末存量的 13.5% 和 3.0%，两类模型代理均约为 9.6%。回放沿用当前投资参数。 [投资和结算实现](../../../crates/sim-core/src/capital.rs)

订单按分部门、分供应商的当月价值记录。数量达到估计折旧前归入更新，以上部分归入扩产。`available` 是补清算前预留的可供数量按发票价计值。补清算可能将原保留额度转给另一位买家。实际交付与付款绑定，随后同月按实付购入量增加生产性存量。CSV 分列给出交付物量、付款和投产量。`order-drivers` 的期初率决定本月订单，期末各项信号经调整后决定下月下单率。

## 同一借款账户的信贷和支出

`credit-trace` 从同一初始状态分叉，按种子、月份和行业借款账户记录工资及期限贷申请、额度、审批、实际放款、到期、回收和核销。工资贷另记续贷申请、已续与未续余额。期限贷按月摊还，达到最终到期日且逾期超过宽限的未偿本金从银行权益扣除。该贷款当期有现金回收时先冲减本金。借款实体是行业企业账户，细分雇主共享其银行账户。`*_raw` 是百万分之一模型货币单位。银行总量在同月各行业行中重复，应取一次。 [金融加速器](https://www.nber.org/papers/w6455) · [SLOOS 的贷款标准与需求口径](https://www.federalreserve.gov/data/sloos.htm)

Seed 42 的公共服务账户在冲击首月，平静和恐慌分支的资本订单均为 0.254713。恐慌使未续本金从 0.000264 增至 0.176706，后者由当期现金偿清。同一恐慌下，抵押折扣使资本付款从 0.191035 降至 0，工资、投入付款和分配首月在两条恐慌分支相同。两条恐慌分支的次月全行实际放款为 3.415782 和 2.875914，分别对应无抵押折扣和有抵押折扣。三种子的这组回放均无核销。受控化工账户在同一期分别到期 1 单位工资贷和期限贷，现金中断且该账户无兜底。按期核销分支比延后核销分支少 2 单位银行权益，在相同贷款申请和绑定的资本充足率约束下，下一笔实际放款也少 2 单位。 [逐账户回放实现](../../../crates/sim-core/examples/capital_calibrate.rs) · [受控情景测试](../../../crates/sim-core/src/engine.rs#L4388)

```powershell
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- assets reality_policy_candidate
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- order-drivers reality_policy_candidate
cargo run --release --locked --offline -p sim-core --example capital_calibrate -- credit-trace reality_policy_candidate
```
